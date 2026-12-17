//! The Statistics pane (`Pane::Statistics`): strictly real local usage metrics
//! computed from retained History entries (zero fabricated or estimated numbers).

use std::collections::{BTreeMap, BTreeSet};

use rune::{El, col, row, text};
use rune_kit::Progress;

use super::controls::{Paint, icon_row, note, section};
use super::icons::{BAR_CHART, CLOCK, SPARKLES, TIMER, WAVE};
use super::lists::section_label;
use super::{Ui, scroll_body};
use crate::calendar::date::{LocalDate, local_date};
use crate::desktop::i18n::{tr, tr_fill};
use crate::history::{CleanupOutcomeKind, HistoryEntry, HistoryKind, now_ms};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct LocalStatistics {
    pub(super) total_dictations: usize,
    pub(super) today_count: usize,
    pub(super) week_count: usize,
    pub(super) month_count: usize,
    pub(super) total_audio_ms: u64,
    pub(super) top_model: Option<String>,
    pub(super) cleaned_count: usize,
    pub(super) avg_words: Option<usize>,
    pub(super) streak_days: usize,
    pub(super) model_counts: Vec<(String, usize)>,
}

/// Computes strictly real statistics from local retained `HistoryEntry` records.
pub(super) fn compute(entries: &[HistoryEntry], reference_ms: u64) -> LocalStatistics {
    let valid: Vec<&HistoryEntry> = entries
        .iter()
        .filter(|e| !e.cancelled && e.kind != HistoryKind::Failed)
        .collect();
    if valid.is_empty() {
        return LocalStatistics::default();
    }

    let ref_date = local_date(i64::try_from(reference_ms).unwrap_or(0));
    let ref_days = ref_date.map(LocalDate::days);

    let mut today_count = 0usize;
    let mut week_count = 0usize;
    let mut month_count = 0usize;
    let mut total_audio_ms = 0u64;
    let mut cleaned_count = 0usize;
    let mut total_words = 0usize;
    let mut model_map: BTreeMap<String, usize> = BTreeMap::new();
    let mut active_days: BTreeSet<i64> = BTreeSet::new();

    for entry in &valid {
        total_audio_ms = total_audio_ms.saturating_add(entry.audio_ms);
        total_words += entry.final_text.split_whitespace().count();
        if entry
            .cleanup
            .as_ref()
            .is_some_and(|c| c.kind == CleanupOutcomeKind::Cleaned)
        {
            cleaned_count += 1;
        }
        if let Some(model) = entry
            .model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
        {
            *model_map.entry(model.to_owned()).or_insert(0) += 1;
        }
        if let Some(d) = local_date(i64::try_from(entry.timestamp_ms).unwrap_or(0)) {
            let day_num = d.days();
            active_days.insert(day_num);
            if let (Some(today_num), Some(today)) = (ref_days, ref_date) {
                if day_num == today_num {
                    today_count += 1;
                }
                let delta = today_num.saturating_sub(day_num);
                if (0..7).contains(&delta) {
                    week_count += 1;
                }
                if d.year == today.year && d.month == today.month {
                    month_count += 1;
                }
            }
        }
    }

    let streak_days = ref_days.map_or(0, |today| compute_streak(&active_days, today));

    let mut model_counts: Vec<(String, usize)> = model_map.into_iter().collect();
    model_counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_model = model_counts.first().map(|(name, _)| name.clone());

    let avg_words = if valid.is_empty() {
        None
    } else {
        Some(total_words / valid.len())
    };

    LocalStatistics {
        total_dictations: valid.len(),
        today_count,
        week_count,
        month_count,
        total_audio_ms,
        top_model,
        cleaned_count,
        avg_words,
        streak_days,
        model_counts,
    }
}

fn compute_streak(active_days: &BTreeSet<i64>, today: i64) -> usize {
    let mut cursor = if active_days.contains(&today) {
        today
    } else if active_days.contains(&(today - 1)) {
        today - 1
    } else {
        return 0;
    };
    let mut streak = 0usize;
    while active_days.contains(&cursor) {
        streak += 1;
        cursor -= 1;
    }
    streak
}

fn value_or_dash(count: usize) -> String {
    if count == 0 {
        "—".to_owned()
    } else {
        count.to_string()
    }
}

fn stat_value(p: Paint, key: &str, value: impl Into<String>) -> El {
    text(value)
        .key(key)
        .font(p.tabular(p.label()))
        .color(p.text())
}

pub(super) fn pane(ui: &Ui, p: Paint) -> El {
    let entries = ui
        .history
        .store()
        .map(|s| s.all_entries())
        .unwrap_or_else(|| ui.history.entries.clone());
    let stats = compute(&entries, now_ms());

    let audio_minutes = if stats.total_audio_ms == 0 {
        "—".to_owned()
    } else {
        format!("{:.1} min", stats.total_audio_ms as f64 / 60_000.0)
    };
    let top_model = stats.top_model.clone().unwrap_or_else(|| "—".to_owned());
    let avg_words = stats
        .avg_words
        .filter(|_| stats.total_dictations > 0)
        .map(|w| w.to_string())
        .unwrap_or_else(|| "—".to_owned());
    let streak = if stats.streak_days == 0 {
        "—".to_owned()
    } else {
        tr_fill("{} days", &stats.streak_days.to_string())
    };

    let overview_rows = vec![
        icon_row(
            p,
            "stats-total-dictations",
            &WAVE,
            tr("Total dictations"),
            Some(tr("Recorded in local History")),
            stat_value(
                p,
                "stats-total-value",
                value_or_dash(stats.total_dictations),
            ),
        ),
        icon_row(
            p,
            "stats-today-week-month",
            &TIMER,
            tr("Today / This week / This month"),
            Some(tr("Local calendar dictations")),
            stat_value(
                p,
                "stats-period-value",
                if stats.total_dictations == 0 {
                    "— / — / —".to_owned()
                } else {
                    format!(
                        "{} / {} / {}",
                        stats.today_count, stats.week_count, stats.month_count
                    )
                },
            ),
        ),
        icon_row(
            p,
            "stats-audio-minutes",
            &CLOCK,
            tr("Total audio minutes"),
            Some(tr("Sum of captured dictation audio")),
            stat_value(p, "stats-audio-value", audio_minutes),
        ),
        icon_row(
            p,
            "stats-avg-words",
            &BAR_CHART,
            tr("Average words per dictation"),
            None,
            stat_value(p, "stats-avg-words-value", avg_words),
        ),
        icon_row(
            p,
            "stats-top-model",
            &WAVE,
            tr("Most used model"),
            None,
            stat_value(p, "stats-top-model-value", top_model),
        ),
        icon_row(
            p,
            "stats-cleanup-count",
            &SPARKLES,
            tr("AI cleanups applied"),
            None,
            stat_value(p, "stats-cleanup-value", value_or_dash(stats.cleaned_count)),
        ),
        icon_row(
            p,
            "stats-streak",
            &TIMER,
            tr("Active streak"),
            Some(tr("Consecutive days with dictations")),
            stat_value(p, "stats-streak-value", streak),
        ),
    ];

    let mut content = super::controls::page("content").child(section(
        p,
        "stats-overview",
        tr("Dictation statistics"),
        overview_rows,
    ));

    if !stats.model_counts.is_empty() {
        let max = stats
            .model_counts
            .first()
            .map(|(_, c)| *c)
            .unwrap_or(1)
            .max(1) as f32;
        let model_rows: Vec<El> = stats
            .model_counts
            .iter()
            .enumerate()
            .map(|(idx, (name, count))| {
                let frac = (*count as f32 / max).clamp(0.05, 1.0);
                row()
                    .key(format!("stats-model-row-{idx}"))
                    .gap(12.0)
                    .center_y()
                    .px(12.0)
                    .py(8.0)
                    .child(
                        text(name.clone())
                            .font(p.label())
                            .color(p.text())
                            .w(180.0)
                            .truncate(),
                    )
                    .child(Progress::new(Some(frac)).build(p.k).grow(1.0))
                    .child(stat_value(
                        p,
                        &format!("stats-model-count-{idx}"),
                        count.to_string(),
                    ))
            })
            .collect();
        content = content.child(
            col()
                .key("stats-models-wrap")
                .gap(6.0)
                .child(section_label(
                    p,
                    "stats-models-title",
                    tr("By speech model"),
                ))
                .child(super::controls::card(p, "stats-models-card", model_rows)),
        );
    } else {
        content = content.child(note(
            "stats-empty-note",
            tr("No recorded dictations yet — counters stay empty until you dictate."),
            p.muted(),
        ));
    }

    scroll_body(p.k, "scroll", content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::CleanupRecord;

    fn make_entry(id: u64, ts_ms: u64, audio_ms: u64, model: &str, cleaned: bool) -> HistoryEntry {
        HistoryEntry {
            cancelled: false,
            id,
            timestamp_ms: ts_ms,
            kind: HistoryKind::Dictation,
            application: None,
            raw_text: "hello world".into(),
            final_text: "Hello, world test.".into(),
            processing: None,
            audio_ms,
            inference_ms: 100,
            total_ms: 200,
            recording_bytes: 0,
            model: Some(model.into()),
            error: None,
            language: None,
            text_ms: None,
            versions: Vec::new(),
            cleanup: cleaned.then(|| CleanupRecord {
                kind: CleanupOutcomeKind::Cleaned,
                provider: Some("Gemini".into()),
                error: None,
                duration_ms: None,
                word_changes: None,
                prompt_label: None,
                prompt_text: None,
            }),
            transcription_breakdown: None,
            vocabulary_terms: None,
            script_converted: false,
        }
    }

    #[test]
    fn empty_history_produces_zero_counts_never_fake_numbers() {
        let stats = compute(&[], 1_765_000_000_000);
        assert_eq!(stats.total_dictations, 0);
        assert_eq!(stats.top_model, None);
        assert_eq!(stats.avg_words, None);
        assert_eq!(stats.streak_days, 0);
    }

    #[test]
    fn computes_real_totals_top_model_and_streak() {
        let now = 1_765_065_600_000u64;
        let day_ms = 86_400_000u64;
        let entries = vec![
            make_entry(1, now, 6_000, "Gemini", true),
            make_entry(2, now - day_ms, 12_000, "Gemini", false),
            make_entry(3, now - 2 * day_ms, 18_000, "Groq", true),
        ];
        let stats = compute(&entries, now);
        assert_eq!(stats.total_dictations, 3);
        assert_eq!(stats.today_count, 1);
        assert_eq!(stats.week_count, 3);
        assert_eq!(stats.total_audio_ms, 36_000);
        assert_eq!(stats.top_model.as_deref(), Some("Gemini"));
        assert_eq!(stats.cleaned_count, 2);
        assert_eq!(stats.avg_words, Some(3));
        assert_eq!(stats.streak_days, 3);
    }
}
