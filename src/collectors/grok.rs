use crate::model::SyncOutcome;
use chrono::{NaiveDate, Utc};
use serde_json::json;
#[cfg(windows)]
use windows::Win32::{
    System::{Com::*, Variant::VARIANT},
    UI::Accessibility::*,
};

pub const DASHBOARD: &str = "https://grok.com/dashboard";

pub fn is_overview(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        == DASHBOARD
}

fn reset_day(label: &str) -> Option<NaiveDate> {
    let date = label
        .trim()
        .strip_prefix("Resets ")?
        .strip_suffix(" (UTC)")?;
    // Chrome and WebView2 can use different locales on the same machine.
    ["%b %e, %Y", "%e %b %Y"]
        .iter()
        .find_map(|format| NaiveDate::parse_from_str(date, format).ok())
}

fn remaining(used: f64) -> Option<f64> {
    (0.0..=100.0).contains(&used).then_some(100.0 - used)
}

fn current_week(day: NaiveDate) -> bool {
    // Grok gives a UTC date without a time. The live meter can still refer
    // to the current period during that date, until the dashboard rolls over.
    (0..=7).contains(&(day - Utc::now().date_naive()).num_days())
}

#[cfg(windows)]
unsafe fn value(el: &IUIAutomationElement) -> Option<String> {
    el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        .and_then(|p| p.CurrentValue())
        .or_else(|_| {
            el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                UIA_LegacyIAccessiblePatternId,
            )?
            .CurrentValue()
        })
        .ok()
        .map(|s| s.to_string())
}

// Limit reads to an active dashboard tab. No browser profile or session access.
#[cfg(windows)]
unsafe fn read_window(
    uia: &IUIAutomation,
    window: &IUIAutomationElement,
) -> Option<(f64, NaiveDate)> {
    let by_type = |kind: UIA_CONTROLTYPE_ID| {
        uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))
            .ok()
    };
    let doc = window
        .FindFirst(TreeScope_Descendants, &by_type(UIA_DocumentControlTypeId)?)
        .ok()?;
    if !is_overview(&value(&doc)?) {
        return None;
    }
    let name = uia
        .CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from("Weekly included usage"))
        .ok()?;
    let meter = doc.FindFirst(TreeScope_Descendants, &name).ok()?;
    let used = if let Ok(range) =
        meter.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
    {
        let max = range.CurrentMaximum().ok()?;
        if max <= 0.0 || range.CurrentMinimum().ok()? != 0.0 {
            return None;
        }
        range.CurrentValue().ok()? * 100.0 / max
    } else {
        value(&meter)?.trim().strip_suffix('%')?.parse().ok()?
    };
    let labels = doc
        .FindAll(TreeScope_Descendants, &by_type(UIA_TextControlTypeId)?)
        .ok()?;
    let day = (0..labels.Length().ok()?)
        .find_map(|i| reset_day(&labels.GetElement(i).ok()?.CurrentName().ok()?.to_string()))?;
    current_week(day).then_some((remaining(used)?, day))
}

#[cfg(windows)]
unsafe fn read_dashboard() -> Option<(f64, NaiveDate)> {
    let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let browser = uia
        .CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("Chrome_WidgetWin_1"),
        )
        .ok()?;
    let windows = uia
        .GetRootElement()
        .ok()?
        .FindAll(TreeScope_Children, &browser)
        .ok()?;
    for i in 0..windows.Length().ok()? {
        let Ok(window) = windows.GetElement(i) else {
            continue;
        };
        if window
            .CurrentName()
            .is_ok_and(|s| s.to_string().contains("Grok Dashboard"))
        {
            if let Some(reading) = read_window(&uia, &window) {
                return Some(reading);
            }
        }
    }
    None
}

pub fn parse_dashboard(raw: &str) -> Option<serde_json::Value> {
    let (used, reset): (f64, String) = serde_json::from_str(raw).ok()?;
    let day = reset_day(&reset)?;
    if !current_week(day) {
        return None;
    }
    Some(json!({"remaining":remaining(used)?, "reset_day":day.to_string(), "automatic":true}))
}

pub fn sync_grok() -> SyncOutcome {
    #[cfg(windows)]
    let reading = {
        // SAFETY: COM interfaces stay on this worker and drop before CoUninitialize.
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                let result = read_dashboard();
                CoUninitialize();
                result
            } else {
                None
            }
        }
    };
    #[cfg(not(windows))]
    let reading: Option<(f64, NaiveDate)> = None;
    match reading {
        Some((left, day)) => SyncOutcome {
            events: vec![],
            snapshot: Some(json!({"remaining":left,"reset_day":day.to_string()})),
            message: "已读取 Grok 控制台的本周剩余额度。".into(),
        },
        None => SyncOutcome {
            events: vec![],
            snapshot: None,
            message: if cfg!(windows) {
                "未读取到本周额度。请在 Chrome 或 Edge 保持 Grok 英文概览页打开，再点「同步」。"
                    .into()
            } else {
                "未读取到本周额度。请在应用内打开 Grok 登录窗口完成同步。".into()
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an active, signed-in Grok dashboard in Chrome or Edge"]
    fn live_meter() {
        let result = sync_grok();
        assert!(result.snapshot.is_some());
    }
    #[test]
    fn accepts_only_current_week_observations() {
        let today = Utc::now().date_naive();
        let payload = |days, used| {
            let date = today + chrono::Duration::days(days);
            json!([used, date.format("Resets %b %e, %Y (UTC)").to_string()]).to_string()
        };
        assert_eq!(
            parse_dashboard(&payload(7, 17.25)).unwrap()["remaining"],
            82.75
        );
        assert_eq!(parse_dashboard(&payload(1, 100.)).unwrap()["remaining"], 0.);
        assert_eq!(parse_dashboard(&payload(0, 25.)).unwrap()["remaining"], 75.);
        for invalid in [
            payload(-1, 1.),
            payload(8, 2.),
            payload(1, 101.),
            "null".into(),
        ] {
            assert!(parse_dashboard(&invalid).is_none());
        }
    }
    #[test]
    fn only_official_overview() {
        assert!(is_overview("https://grok.com/dashboard/?x=abc"));
        assert!(!is_overview("https://grok.com.example/dashboard"));
        assert!(!is_overview("https://grok.com/dashboard/billing"));
    }
    #[test]
    fn weekly_quota_bounds() {
        assert_eq!(remaining(0.), Some(100.));
        assert_eq!(remaining(100.), Some(0.));
        assert_eq!(remaining(38.25), Some(61.75));
        assert!(
            remaining(-1.).is_none() && remaining(150.).is_none() && remaining(f64::NAN).is_none()
        );
        assert!(reset_day("Resets Jan 2, 2027 (UTC)").is_some());
        assert_eq!(
            reset_day("Resets 2 Jan 2027 (UTC)"),
            reset_day("Resets Jan 2, 2027 (UTC)")
        );
        assert!(reset_day("Resets 21 Aug 2027 (UTC)").is_some());
        assert!(reset_day("Renews Jan 2, 2027 (UTC)").is_none());
    }
}
