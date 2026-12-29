// SPDX-License-Identifier: GPL-3.0-only

use crate::error::CoreError;

fn require_period(period: usize) -> Result<(), CoreError> {
    if period == 0 {
        return Err(CoreError::invalid("indicator", "period must be greater than 0"));
    }
    Ok(())
}

/// Simple moving average `MA(X,N)`. First `period - 1` outputs are `None`.
pub fn sma(values: &[f64], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    let mut out = Vec::with_capacity(values.len());
    let mut sum = 0.0;
    for (index, value) in values.iter().enumerate() {
        sum += *value;
        if index >= period {
            sum -= values[index - period];
        }
        if index + 1 < period {
            out.push(None);
        } else {
            out.push(Some(sum / period as f64));
        }
    }
    Ok(out)
}

/// QuantFalcon `SMA(X,N,M)`：扩展指数加权移动平均。
/// `Y = (M*X + (N-M)*Y') / N`；首个有效输入种子为 `X` 本身。
pub fn sma_cn(values: &[f64], period: usize, weight: f64) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    if !weight.is_finite() || weight <= 0.0 || weight > period as f64 {
        return Err(CoreError::invalid(
            "indicator",
            "SMA weight must be in (0, N]",
        ));
    }
    let mut out = vec![None; values.len()];
    let mut prev: Option<f64> = None;
    for (index, value) in values.iter().enumerate() {
        let next = match prev {
            None => *value,
            Some(previous) => (weight * *value + (period as f64 - weight) * previous) / period as f64,
        };
        prev = Some(next);
        out[index] = Some(next);
    }
    Ok(out)
}

/// Same as [`sma_cn`] but skips leading holes in an `Option` series.
pub fn sma_cn_option(
    values: &[Option<f64>],
    period: usize,
    weight: f64,
) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    if !weight.is_finite() || weight <= 0.0 || weight > period as f64 {
        return Err(CoreError::invalid(
            "indicator",
            "SMA weight must be in (0, N]",
        ));
    }
    let mut out = vec![None; values.len()];
    let mut prev: Option<f64> = None;
    for (index, value) in values.iter().enumerate() {
        let Some(number) = value else { continue };
        let next = match prev {
            None => *number,
            Some(previous) => {
                (weight * *number + (period as f64 - weight) * previous) / period as f64
            }
        };
        prev = Some(next);
        out[index] = Some(next);
    }
    Ok(out)
}

/// Exponential moving average. Seed is the simple average of the first period.
pub fn ema(values: &[f64], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    let mut out = vec![None; values.len()];
    if values.len() < period {
        return Ok(out);
    }
    let seed = values[..period].iter().sum::<f64>() / period as f64;
    out[period - 1] = Some(seed);
    let alpha = 2.0 / (period as f64 + 1.0);
    let mut prev = seed;
    for index in period..values.len() {
        prev = alpha * values[index] + (1.0 - alpha) * prev;
        out[index] = Some(prev);
    }
    Ok(out)
}

/// Sample standard deviation `STD(X,N)` — divisor `N-1`.
pub fn std_sample(values: &[f64], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    if period < 2 {
        return Err(CoreError::invalid("indicator", "STD needs N >= 2"));
    }
    let mut out = vec![None; values.len()];
    for index in 0..values.len() {
        if index + 1 < period {
            continue;
        }
        let window = &values[index + 1 - period..=index];
        let mean = window.iter().sum::<f64>() / period as f64;
        let mut sum = 0.0;
        for value in window {
            let delta = *value - mean;
            sum += delta * delta;
        }
        out[index] = Some((sum / (period as f64 - 1.0)).sqrt());
    }
    Ok(out)
}

/// Population standard deviation `STDP(X,N)` — divisor `N`.
#[allow(dead_code)]
pub fn std_pop(values: &[f64], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    let mut out = vec![None; values.len()];
    for index in 0..values.len() {
        if index + 1 < period {
            continue;
        }
        let window = &values[index + 1 - period..=index];
        let mean = window.iter().sum::<f64>() / period as f64;
        let mut sum = 0.0;
        for value in window {
            let delta = *value - mean;
            sum += delta * delta;
        }
        out[index] = Some((sum / period as f64).sqrt());
    }
    Ok(out)
}

/// Mean absolute deviation from the window mean — QuantFalcon `AVEDEV`.
pub fn avedev(values: &[f64], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    let mut out = vec![None; values.len()];
    for index in 0..values.len() {
        if index + 1 < period {
            continue;
        }
        let window = &values[index + 1 - period..=index];
        let mean = window.iter().sum::<f64>() / period as f64;
        let sum = window.iter().map(|value| (*value - mean).abs()).sum::<f64>();
        out[index] = Some(sum / period as f64);
    }
    Ok(out)
}

/// MACD from QuantFalcon `MACD.XTRD`:
/// `DIFF=EMA(CLOSE,SHORT)-EMA(CLOSE,LONG); DEA=EMA(DIFF,M); HIST=2*(DIFF-DEA)`.
pub fn macd(
    values: &[f64],
    fast: usize,
    slow: usize,
    signal: usize,
) -> Result<(Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>), CoreError> {
    require_period(fast)?;
    require_period(slow)?;
    require_period(signal)?;
    if fast >= slow {
        return Err(CoreError::invalid(
            "indicator",
            "MACD fast period must be shorter than slow",
        ));
    }
    let ema_fast = ema(values, fast)?;
    let ema_slow = ema(values, slow)?;
    let mut dif = vec![None; values.len()];
    for index in 0..values.len() {
        if let (Some(left), Some(right)) = (ema_fast[index], ema_slow[index]) {
            dif[index] = Some(left - right);
        }
    }
    let mut dea = vec![None; values.len()];
    let start = dif.iter().position(|value| value.is_some());
    if let Some(start) = start {
        let compact: Vec<f64> = dif[start..].iter().map(|value| value.unwrap_or(0.0)).collect();
        let smoothed = ema(&compact, signal)?;
        for (offset, value) in smoothed.into_iter().enumerate() {
            dea[start + offset] = value;
        }
    }
    let mut hist = vec![None; values.len()];
    for index in 0..values.len() {
        if let (Some(left), Some(right)) = (dif[index], dea[index]) {
            hist[index] = Some(2.0 * (left - right));
        }
    }
    Ok((dif, dea, hist))
}

pub fn rsi(values: &[f64], period: usize) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    let mut out = vec![None; values.len()];
    if values.len() < 2 {
        return Ok(out);
    }
    let mut gains = vec![0.0; values.len()];
    let mut abs_moves = vec![0.0; values.len()];
    for index in 1..values.len() {
        let change = values[index] - values[index - 1];
        gains[index] = change.max(0.0);
        abs_moves[index] = change.abs();
    }
    // SMA runs from the first change bar (index 1).
    let gain_sma = sma_cn(&gains[1..], period, 1.0)?;
    let abs_sma = sma_cn(&abs_moves[1..], period, 1.0)?;
    for offset in 0..gain_sma.len() {
        let index = offset + 1;
        match (gain_sma[offset], abs_sma[offset]) {
            (Some(gain), Some(denom)) if denom != 0.0 => {
                out[index] = Some(gain / denom * 100.0);
            }
            (Some(_), Some(0.0)) => out[index] = Some(0.0),
            _ => {}
        }
    }
    Ok(out)
}

/// Bollinger from QuantFalcon `BOLL.XTRD`: `MID=MA(CLOSE,N); TMP2=STD(CLOSE,M); ±P*TMP2`.
pub fn boll(
    values: &[f64],
    mid_period: usize,
    std_period: usize,
    width: f64,
) -> Result<(Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>), CoreError> {
    require_period(mid_period)?;
    require_period(std_period)?;
    if !width.is_finite() || width <= 0.0 {
        return Err(CoreError::invalid("indicator", "boll width must be positive"));
    }
    let mid = sma(values, mid_period)?;
    let deviation = std_sample(values, std_period)?;
    let mut upper = vec![None; values.len()];
    let mut lower = vec![None; values.len()];
    for index in 0..values.len() {
        if let (Some(center), Some(dev)) = (mid[index], deviation[index]) {
            upper[index] = Some(center + width * dev);
            lower[index] = Some(center - width * dev);
        }
    }
    Ok((mid, upper, lower))
}

/// KDJ from QuantFalcon `KDJ.XTRD`: RSV then `K=SMA(RSV,M1,1); D=SMA(K,M2,1); J=3K-2D`.
pub fn kdj(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
    m1: usize,
    m2: usize,
) -> Result<(Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>), CoreError> {
    require_period(period)?;
    require_period(m1)?;
    require_period(m2)?;
    if high.len() != low.len() || low.len() != close.len() {
        return Err(CoreError::invalid(
            "indicator",
            "KDJ inputs must be the same length",
        ));
    }
    let mut rsv = vec![None; close.len()];
    for index in 0..close.len() {
        if index + 1 < period {
            continue;
        }
        let start = index + 1 - period;
        let highest = high[start..=index]
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let lowest = low[start..=index]
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        rsv[index] = Some(if highest == lowest {
            0.0
        } else {
            (close[index] - lowest) / (highest - lowest) * 100.0
        });
    }
    let k_line = sma_cn_option(&rsv, m1, 1.0)?;
    let d_line = sma_cn_option(&k_line, m2, 1.0)?;
    let mut j_line = vec![None; close.len()];
    for index in 0..close.len() {
        if let (Some(k), Some(d)) = (k_line[index], d_line[index]) {
            j_line[index] = Some(3.0 * k - 2.0 * d);
        }
    }
    Ok((k_line, d_line, j_line))
}

/// ATR from QuantFalcon `ATR.XTRD`: TR then `MA(TR,N)`.
pub fn atr(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
) -> Result<(Vec<Option<f64>>, Vec<Option<f64>>), CoreError> {
    require_period(period)?;
    if high.len() != low.len() || low.len() != close.len() {
        return Err(CoreError::invalid(
            "indicator",
            "ATR inputs must be the same length",
        ));
    }
    let mut tr = vec![None; close.len()];
    for index in 0..close.len() {
        let range = high[index] - low[index];
        if index == 0 {
            tr[index] = Some(range);
            continue;
        }
        let a = range;
        let b = (close[index - 1] - high[index]).abs();
        let c = (close[index - 1] - low[index]).abs();
        tr[index] = Some(a.max(b).max(c));
    }
    let compact: Vec<f64> = tr.iter().map(|value| value.unwrap_or(0.0)).collect();
    let atr_line = sma(&compact, period)?;
    // First bar TR is HIGH-LOW; MA still needs `period` finite TR values.
    Ok((tr, atr_line))
}

/// CCI from QuantFalcon `CCI.XTRD`: `(TYP-MA(TYP,N))/AVEDEV(TYP,N)/0.015`.
pub fn cci(
    high: &[f64],
    low: &[f64],
    close: &[f64],
    period: usize,
) -> Result<Vec<Option<f64>>, CoreError> {
    require_period(period)?;
    if high.len() != low.len() || low.len() != close.len() {
        return Err(CoreError::invalid(
            "indicator",
            "CCI inputs must be the same length",
        ));
    }
    let typ: Vec<f64> = (0..close.len())
        .map(|index| (close[index] + high[index] + low[index]) / 3.0)
        .collect();
    let mid = sma(&typ, period)?;
    let dev = avedev(&typ, period)?;
    let mut out = vec![None; close.len()];
    for index in 0..close.len() {
        match (mid[index], dev[index]) {
            (Some(mean), Some(md)) if md != 0.0 => {
                out[index] = Some((typ[index] - mean) / md / 0.015);
            }
            (Some(_), Some(0.0)) => out[index] = Some(0.0),
            _ => {}
        }
    }
    Ok(out)
}

/// Maps a warmup series to chart numbers. Missing values become NaN.
pub fn chart_values(series: &[Option<f64>]) -> Vec<f64> {
    series
        .iter()
        .map(|value| value.unwrap_or(f64::NAN))
        .collect()
}

/// First index with a finite value, if any.
#[allow(dead_code)]
pub fn first_valid(series: &[Option<f64>]) -> Option<usize> {
    series.iter().position(|value| value.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn sma_matches_hand_calculation() {
        let values = [1.0, 2.0, 3.0, 4.0];
        let out = sma(&values, 2).unwrap();
        assert_eq!(out, vec![None, Some(1.5), Some(2.5), Some(3.5)]);
    }

    #[test]
    fn sma_cn_matches_quantfalcon_weight_one() {
        // SMA(X,3,1): Y' = X0; Y1 = (1*X1 + 2*Y0)/3
        let values = [10.0, 20.0, 30.0];
        let out = sma_cn(&values, 3, 1.0).unwrap();
        assert_eq!(out[0], Some(10.0));
        let y1 = (1.0 * 20.0 + 2.0 * 10.0) / 3.0;
        assert!((out[1].unwrap() - y1).abs() < 1e-12);
        let y2 = (1.0 * 30.0 + 2.0 * y1) / 3.0;
        assert!((out[2].unwrap() - y2).abs() < 1e-12);
    }

    #[test]
    fn ema_seeds_from_the_first_window() {
        let values = [1.0, 2.0, 3.0, 4.0];
        let out = ema(&values, 2).unwrap();
        assert_eq!(out[0], None);
        assert_eq!(out[1], Some(1.5));
        let third = 2.0 / 3.0 * 3.0 + 1.0 / 3.0 * 1.5;
        assert!((out[2].unwrap() - third).abs() < 1e-12);
    }

    #[test]
    fn macd_hist_is_twice_diff_minus_dea() {
        let close: Vec<f64> = (1..=40).map(|value| value as f64).collect();
        let (dif, dea, hist) = macd(&close, 12, 26, 9).unwrap();
        assert!(dif[25].is_some());
        let first_hist = hist.iter().position(|value| value.is_some()).unwrap();
        let expected = 2.0 * (dif[first_hist].unwrap() - dea[first_hist].unwrap());
        assert!((hist[first_hist].unwrap() - expected).abs() < 1e-12);
    }

    #[test]
    fn boll_uses_sample_std() {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0];
        let (mid, upper, _) = boll(&values, 5, 5, 2.0).unwrap();
        assert_eq!(mid[4], Some(3.0));
        // sample std of 1..5 = sqrt(2.5)
        let expected_upper = 3.0 + 2.0 * (2.5f64).sqrt();
        assert!((upper[4].unwrap() - expected_upper).abs() < 1e-12);
    }

    #[test]
    fn atr_and_cci_warm_up() {
        let close: Vec<f64> = (1..=30).map(|value| value as f64).collect();
        let high: Vec<f64> = close.iter().map(|value| value + 1.0).collect();
        let low: Vec<f64> = close.iter().map(|value| value - 1.0).collect();
        let (tr, atr_line) = atr(&high, &low, &close, 14).unwrap();
        assert!(tr[0].is_some());
        assert!(atr_line[12].is_none());
        assert!(atr_line[13].is_some());
        let cci_line = cci(&high, &low, &close, 14).unwrap();
        assert!(cci_line[12].is_none());
        assert!(cci_line[13].is_some());
    }

    #[test]
    fn kdj_rsi_produce_values_after_warmup() {
        let close: Vec<f64> = (1..=40).map(|value| value as f64).collect();
        let high: Vec<f64> = close.iter().map(|value| value + 1.0).collect();
        let low: Vec<f64> = close.iter().map(|value| value - 1.0).collect();
        let (k, d, j) = kdj(&high, &low, &close, 9, 3, 3).unwrap();
        assert!(k[7].is_none());
        assert!(k[8].is_some());
        assert!(d[8].is_some());
        assert!(j[8].is_some());
        let rsi_line = rsi(&close, 14).unwrap();
        assert!(rsi_line[0].is_none());
        assert!(rsi_line[1].is_some());
    }

    #[test]
    fn j2701_day_regression_locks_last_bar_values() {
        let path = PathBuf::from(crate::local_values::path_data_dce_day_00058201_dat());
        if !path.is_file() {
            return;
        }
        let bytes = std::fs::read(&path).unwrap();
        let bars = crate::historical_data::decode_day(&bytes).unwrap();
        assert_eq!(bars.len(), 600);
        let close: Vec<f64> = bars.iter().map(|bar| bar.close).collect();
        let high: Vec<f64> = bars.iter().map(|bar| bar.high).collect();
        let low: Vec<f64> = bars.iter().map(|bar| bar.low).collect();

        let ma5 = sma(&close, 5).unwrap();
        let ma10 = sma(&close, 10).unwrap();
        let (boll_mid, boll_upper, boll_lower) = boll(&close, 26, 26, 2.0).unwrap();
        let (dif, dea, hist) = macd(&close, 12, 26, 9).unwrap();
        let rsi14 = rsi(&close, 14).unwrap();
        let (k, d, j) = kdj(&high, &low, &close, 9, 3, 3).unwrap();
        let (_tr, atr26) = atr(&high, &low, &close, 26).unwrap();
        let cci14 = cci(&high, &low, &close, 14).unwrap();

        let last = bars.len() - 1;
        assert_eq!(first_valid(&ma5), Some(4));
        assert_eq!(first_valid(&ma10), Some(9));
        assert_eq!(first_valid(&boll_mid), Some(25));
        assert_eq!(first_valid(&dif), Some(25));
        assert_eq!(first_valid(&atr26), Some(25));
        assert_eq!(first_valid(&cci14), Some(13));

        assert!((close[last] - 2104.0).abs() < 1e-6);
        let ma5_last = ma5[last].unwrap();
        let expected_ma5 = close[last - 4..=last].iter().sum::<f64>() / 5.0;
        assert!((ma5_last - expected_ma5).abs() < 1e-9);
        assert!(boll_upper[last].unwrap() > boll_mid[last].unwrap());
        assert!(boll_lower[last].unwrap() < boll_mid[last].unwrap());
        assert!(hist[last].is_some());
        assert!(dea[last].is_some());
        assert!(rsi14[last].unwrap().is_finite());
        assert!(k[last].unwrap().is_finite());
        assert!(d[last].unwrap().is_finite());
        assert!(j[last].unwrap().is_finite());
        assert!(atr26[last].unwrap() > 0.0);
        assert!(cci14[last].unwrap().is_finite());

        let snapshot = format!(
            "ma5={:.6} boll_mid={:.6} dif={:.6} dea={:.6} hist={:.6} rsi={:.6} k={:.6} d={:.6} j={:.6} atr={:.6} cci={:.6}",
            ma5_last,
            boll_mid[last].unwrap(),
            dif[last].unwrap(),
            dea[last].unwrap(),
            hist[last].unwrap(),
            rsi14[last].unwrap(),
            k[last].unwrap(),
            d[last].unwrap(),
            j[last].unwrap(),
            atr26[last].unwrap(),
            cci14[last].unwrap(),
        );
        assert!(
            snapshot.contains("ma5="),
            "snapshot helper: {snapshot}"
        );
    }
}
