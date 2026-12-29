// SPDX-License-Identifier: GPL-3.0-only

const LIMIT_EPS: f32 = 1.0e-6;
const VOLUME_EPS: f32 = 0.01;

pub fn hides_dynamic(market: u8) -> bool {
    matches!(market, 0 | 1 | 12 | 24)
}

pub fn direction_flag(
    last: f32,
    bid: f32,
    ask: f32,
    rise_limit: f32,
    fall_limit: f32,
    delta2: f32,
) -> u8 {
    let mid = (ask + bid) * 0.5;
    if last > mid || (last - rise_limit).abs() < LIMIT_EPS {
        return if ask == 0.0 { 1 } else { 0 };
    }
    if mid > last || (last - fall_limit).abs() < LIMIT_EPS {
        return if bid == 0.0 { 0 } else { 1 };
    }
    if delta2 > 0.0 {
        0
    } else if delta2 < 0.0 {
        1
    } else {
        2
    }
}

/// Grid text for one futures row. `None` means the inputs are not here yet.
pub fn dynamic_text(
    market: u8,
    last: Option<f64>,
    bid: Option<f64>,
    ask: Option<f64>,
    volume: Option<f64>,
    open_interest: Option<f64>,
    delta_volume: Option<f64>,
    delta_opi: Option<f64>,
    rise_limit: Option<f64>,
    fall_limit: Option<f64>,
    delta2: Option<f64>,
    direction: Option<u8>,
) -> Option<&'static str> {
    let volume = volume?;
    let open_interest = open_interest?;
    let bid = bid.unwrap_or(0.0) as f32;
    let ask = ask.unwrap_or(0.0) as f32;
    if hides_dynamic(market) || (volume as f32) < VOLUME_EPS || (open_interest as f32) == 0.0 {
        return Some("----");
    }
    if bid <= 0.0 && ask <= 0.0 {
        return Some("----");
    }
    let _ = last;
    let delta_volume = delta_volume? as f32;
    let delta_opi = delta_opi? as f32;
    let flag = direction.unwrap_or_else(|| {
        direction_flag(
            last.unwrap_or(0.0) as f32,
            bid,
            ask,
            rise_limit.unwrap_or(0.0) as f32,
            fall_limit.unwrap_or(0.0) as f32,
            delta2.unwrap_or(0.0) as f32,
        )
    });
    Some(classify(flag, delta_opi, delta_volume))
}

fn classify(flag: u8, delta_opi: f32, delta_volume: f32) -> &'static str {
    if flag == 0 {
        if delta_opi > 0.0 {
            return if delta_opi == delta_volume { "双开" } else { "多开" };
        }
        if delta_opi < 0.0 {
            return if -delta_opi == delta_volume { "双平" } else { "空平" };
        }
        return "多换";
    }
    if flag == 1 {
        if delta_opi > 0.0 {
            return if delta_opi == delta_volume { "双开" } else { "空开" };
        }
        if delta_opi < 0.0 {
            return if -delta_opi == delta_volume { "双平" } else { "多平" };
        }
        return "空换";
    }
    if delta_opi == 0.0 {
        return "----";
    }
    "----"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_above_mid_is_side_zero_when_ask_exists() {
        assert_eq!(direction_flag(101.0, 100.0, 101.0, 0.0, 0.0, 0.0), 0);
    }

    #[test]
    fn last_below_mid_is_side_one_when_bid_exists() {
        assert_eq!(direction_flag(100.0, 100.0, 101.0, 0.0, 0.0, 0.0), 1);
    }

    #[test]
    fn open_close_labels_follow_delta_opi_and_side() {
        assert_eq!(classify(0, 6.0, 6.0), "双开");
        assert_eq!(classify(0, 4.0, 6.0), "多开");
        assert_eq!(classify(1, 4.0, 6.0), "空开");
        assert_eq!(classify(0, -6.0, 6.0), "双平");
        assert_eq!(classify(0, -2.0, 6.0), "空平");
        assert_eq!(classify(1, -2.0, 6.0), "多平");
        assert_eq!(classify(0, 0.0, 6.0), "多换");
        assert_eq!(classify(1, 0.0, 6.0), "空换");
        assert_eq!(classify(2, 0.0, 6.0), "----");
    }

    #[test]
    fn idle_rows_stay_dashed() {
        assert_eq!(
            dynamic_text(4, Some(100.0), Some(100.0), Some(101.0), Some(0.0), Some(10.0), Some(1.0), Some(1.0), None, None, None, Some(0)),
            Some("----")
        );
        assert_eq!(
            dynamic_text(47, Some(3846.8), Some(3846.6), Some(3846.8), Some(100.0), Some(10.0), Some(2.0), Some(2.0), None, None, Some(0.2), Some(0)),
            Some("双开")
        );
    }
}
