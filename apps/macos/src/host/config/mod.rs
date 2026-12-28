//! 配置热加载：config.toml 改了就整份重新套用到 Engine 与窗口；激活期间的定时事务。

mod text_replacements;
mod watch;

pub(super) use text_replacements::TextReplacement;
pub(super) use watch::ConfigWatch;

use super::init::{load_emoji_tables, load_glossary};
use super::*;

impl Host {
    /// 把当前配置推给 Engine 与界面: 模糊音 / 模式键 / 翻页 / 外观直接设; 学习语言变了换释义表;
    /// 最后刷新菜单勾选与设置窗口.
    pub fn apply_config(&mut self, force: bool) {
        let config = self.settings.config().clone();
        self.engine.set_fuzzy(config.fuzzy);
        self.engine.set_traditional_mode(config.general.traditional);
        self.engine
            .set_full_width_punctuation(config.general.full_width_punctuation);
        self.apply_custom_phrases(&config);
        self.engine.set_mode_keys(config.shortcut.mode);
        self.engine.set_chinese_first(config.general.chinese_first);
        self.engine
            .set_shift_letter_compose(config.general.shift_letter.compose());
        self.apply_scheme(config.general.scheme(), config.general.wubi());
        self.engine
            .set_shuangpin_raw_preedit(config.general.shuangpin_raw_preedit);
        self.engine
            .set_shuangpin_repair_position(config.general.shuangpin_repair_position());
        self.engine.set_learning(config.general.learning);
        logging::set_level(config.general.log_level);
        let (translation, translation_second) = config.shortcut.translation_keys();
        self.translation_keys = (translation.key(), translation_second.key());
        self.delete_keys = config.shortcut.delete_keys().key();
        self.adjust_keys = config.shortcut.adjust_frequency.key();
        let (highlight_down, highlight_up) = config.shortcut.highlight_keys();
        self.highlight_down = highlight_down.key();
        self.highlight_up = highlight_up.key();
        self.translate_keys = config.shortcut.translate_selection.key();
        self.learn_phrase_keys = config.shortcut.learn_phrase.key();
        self.punctuation_toggle_keys = config.shortcut.punctuation_toggle.key();
        self.look_up_keys = config.shortcut.look_up.key();
        self.page_size = config.general.page_size();
        self.page_keys = config.general.page_keys();
        self.preedit_mode = config.general.preedit;
        self.english_candidates = config.general.english_candidates;
        self.english_mode = config.general.english_mode;
        self.mode_badge = config.general.mode_badge;
        self.punctuation_first = config.general.punctuation_first;
        self.mac_switch = config.shortcut.mac_switch_plan();
        self.mac_caps_lock_switch = config.shortcut.mac_caps_lock_switch;
        self.apps = config.apps.clone();
        self.window.set_theme(config.general.theme);
        self.badge.set_theme(config.general.theme);
        self.window.set_layout(config.general.layout);
        if self.layout != config.general.layout
            || self.horizontal_grid != config.general.horizontal_grid
        {
            self.layout = config.general.layout;
            self.horizontal_grid = config.general.horizontal_grid;
            self.session.collapse();
        }
        self.window.set_font(&config.general.font);
        self.window.set_renderer(config.general.renderer);
        self.apply_learning_language(&config.general);
        self.apply_emoji(&config.general);
        if self.input_log_enabled != Some(config.general.input_log) {
            self.input_log_enabled = Some(config.general.input_log);
            self.open_input_log(config.general.input_log);
        }
        if force || config.dictionaries != self.applied_dictionaries {
            self.reload_dictionaries();
        }
        // 模式跟着配置一起刷: 关掉 Caps Lock 切换或整个英文模式后, 指示器要立刻改回「中」
        let english = self.refresh_mode();
        // 标点状态也上标题 (中文模式下「中。」/「中.」), 切全角开关后立即能看到
        self.indicator
            .set_punctuation(config.general.full_width_punctuation);
        self.indicator.update(english);
        self.menu.sync(&config, self.settings.error());
        self.dictionary_list = self.dictionary_infos();
        self.preferences.sync(
            &config,
            self.settings.error(),
            &self.dictionary_list,
            &self.update_status,
        );
        self.sync_update();
    }

    /// 配置里的自定义短语，`[general] system_text_replacements` 开着时再并上系统的文本替换，一起推给 Engine。
    fn apply_custom_phrases(&mut self, config: &qingjian_platform::Config) {
        let phrases = if config.general.system_text_replacements {
            qingjian_core::custom_phrase::merge_replacements(
                &config.custom_phrases,
                self.text_replacements
                    .iter()
                    .map(|(code, text)| (code.as_str(), text.as_str())),
            )
        } else {
            config.custom_phrases.clone()
        };
        if let Err(error) = self.engine.set_custom_phrases(phrases) {
            tracing::warn!(%error, "自定义短语配置未应用");
        }
    }

    /// 重读系统的文本替换（激活输入法时调，系统设置里改过就能跟上）；列表变了才重新套用短语。
    pub fn refresh_text_replacements(&mut self) {
        let latest = text_replacements::read_system();
        if latest == self.text_replacements {
            return;
        }
        tracing::info!(count = latest.len(), "系统文本替换已读取");
        self.text_replacements = latest;
        let config = self.settings.config().clone();
        if config.general.system_text_replacements {
            self.apply_custom_phrases(&config);
        }
    }

    /// 学习语言变了就换释义表，`off` 换成不翻译；文件缺失或坏了保持原样，只记日志。
    pub(super) fn apply_learning_language(&mut self, general: &GeneralConfig) {
        if general.learning_language_off() {
            if self.learning_language.take().is_some() {
                self.engine.set_translator(Box::new(NoTranslator));
                tracing::info!("学习语言已关，不显示译文");
            }
            return;
        }
        let code = general.learning_language.as_str();
        let Ok(language) = code.parse::<Language>() else {
            tracing::warn!(code, "不认识的学习语言，保持不变");
            return;
        };
        if self.learning_language == Some(language) {
            return;
        }
        match load_glossary(language) {
            Ok(glossary) => {
                tracing::info!(
                    language = language.code(),
                    glosses = glossary.len(),
                    "释义表已切换"
                );
                self.engine.set_translator(Box::new(glossary));
                self.learning_language = Some(language);
            }
            Err(error) => tracing::warn!(%error, "释义表加载失败，学习语言不变"),
        }
    }

    /// emoji 开关变了就装 / 卸 emoji 表；表读不了时保持原样，只记日志。
    fn apply_emoji(&mut self, general: &GeneralConfig) {
        if general.emoji == self.emoji_enabled {
            return;
        }
        if !general.emoji {
            self.engine.set_emoji(None);
            self.emoji_enabled = false;
            tracing::info!("emoji 提示已关");
            return;
        }
        match load_emoji_tables(&["emoji-zh.tsv", "emoji-en.tsv"]) {
            Some(table) => {
                tracing::info!(words = table.len(), "emoji 表已重新加载");
                self.engine.set_emoji(Some(table));
                self.emoji_enabled = true;
            }
            None => tracing::warn!("找不到 emoji 表，emoji 提示仍关着"),
        }
    }

    /// 配置文件被手改过就热加载；激活输入法时和监视定时器都会调。
    pub fn reload_config_if_changed(&mut self) {
        if self.settings.reload_if_changed() {
            self.apply_config(false);
        }
    }

    /// 激活期间的定时器每秒调一次：看配置文件，再看学习数据要不要落盘。
    /// 学习数据原本只在停用输入法时保存，进程被 launchd 杀掉就丢一整段；现在最多丢 [`LEARNING_FLUSH_INTERVAL`] 这么久。
    /// 没有新数据时 flush 是空操作（各表按 dirty 位判断），不会每分钟碰一次磁盘。
    pub fn tick(&mut self) {
        self.reload_config_if_changed();
        if self.last_flush.elapsed() >= LEARNING_FLUSH_INTERVAL {
            self.engine.flush_learning();
            self.last_flush = std::time::Instant::now();
        }
        if let Some(updates) = &self.updates {
            updates.poll(&self.settings.config().update);
        }
        self.sync_update();
    }

    /// 检查更新的状态变了就刷菜单里的「有新版本」与「关于」页；没变什么都不做。
    pub fn sync_update(&mut self) {
        let Some(updates) = &self.updates else {
            return;
        };
        let config = self.settings.config();
        let status = UpdateStatus {
            available: updates.available(&config.update).map(|found| found.version),
            checking: updates.checking(),
            checked: updates.checked_at() > 0,
            dev_build: updates.is_dev_build(),
        };
        if status != self.update_status {
            self.menu.sync_update(status.available.as_deref());
            self.preferences.sync_update(config, &status);
            self.update_status = status;
        }
    }

    /// 按配置的两条轴装配引擎：拼音侧（全拼 / 双拼 / 注音 / 关）与形码侧（五笔）。
    /// 两边都开就是混输——编码打全的形码候选在前，见 `Engine::query_mixed`。
    ///
    /// 开了形码却找不到码表时只警告并退回只用拼音——配置说五笔、引擎一个字都打不出更糟。
    fn apply_scheme(&mut self, pinyin: Scheme, wubi: bool) {
        self.engine.set_shuangpin(pinyin.shuangpin());
        self.engine.set_zhuyin_mode(pinyin == Scheme::Zhuyin);
        // 拼音侧关掉且形码开着才是「只用形码」；两边都关着时留拼音兜底（否则一个候选都没有）
        self.engine.set_phonetic(pinyin.is_on() || !wubi);
        if !wubi {
            self.engine.set_code_table(None);
            return;
        }
        let Some(path) = paths::code_table_path() else {
            tracing::warn!("选了形码方案但找不到码表，仍按拼音输入；随包数据里应当带一份");
            self.engine.set_code_table(None);
            return;
        };
        match qingjian_dictionary::CodeTable::from_path(&path) {
            Ok(table) => {
                tracing::info!(table = %path.display(), entries = table.len(), "形码码表已载入");
                self.engine.set_code_table(Some(table));
            }
            Err(error) => {
                tracing::error!(%error, table = %path.display(), "形码码表读不了，仍按拼音输入");
                self.engine.set_code_table(None);
            }
        }
    }
}
