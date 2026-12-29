// SPDX-License-Identifier: GPL-3.0-only
//! Intraday point type. No local timeshare record has confirmed these fields.

#[derive(Debug, Clone, PartialEq)]
pub struct MinutePoint {
    pub time_unix: i64,
    pub price: f64,
    pub volume: f64,
}

/// Sorts by time and drops an exact repeated timestamp by keeping the later record.
/// Invalid non-finite prices or negative volumes are removed.
pub fn normalize_points(mut points: Vec<MinutePoint>) -> Vec<MinutePoint> {
    points.retain(|point| point.price.is_finite() && point.volume.is_finite() && point.volume >= 0.0);
    points.sort_by_key(|point| point.time_unix);
    let mut result: Vec<MinutePoint> = Vec::with_capacity(points.len());
    for point in points {
        if result.last().is_some_and(|previous| previous.time_unix == point.time_unix) {
            result.pop();
        }
        result.push(point);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_and_removes_duplicate_and_invalid_points() {
        let points = normalize_points(vec![
            MinutePoint { time_unix: 20, price: 2.0, volume: 1.0 },
            MinutePoint { time_unix: 10, price: 1.0, volume: 1.0 },
            MinutePoint { time_unix: 20, price: 3.0, volume: 2.0 },
            MinutePoint { time_unix: 30, price: f64::NAN, volume: 1.0 },
            MinutePoint { time_unix: 40, price: 4.0, volume: -1.0 },
        ]);
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].time_unix, 10);
        assert_eq!(points[1].price, 3.0);
    }
}
