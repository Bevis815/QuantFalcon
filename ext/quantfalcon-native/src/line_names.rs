// SPDX-License-Identifier: GPL-3.0-only

pub fn line_cname(kind: i32) -> &'static str {
    match kind {
        9 => "趋势线",
        11 => "黄金率",
        12 => "甘氏线",
        13 => "阻速线",
        25 => "线段",
        28 => "波浪尺",
        37 => "通道线",
        39 => "水平线",
        45 => "箱体",
        46 => "三角形",
        53 => "线性回归带",
        54 => "回归通道",
        55 => "量度目标",
        56 => "百分比线",
        70 => "射线",
        112 => "黄金价位线",
        130 => "云趋势线",
        _ => "云趋势线",
    }
}

pub fn kind_id(kind: &str) -> Option<i32> {
    match kind {
        "trend" => Some(9),
        "hline" => Some(39),
        "ray" => Some(70),
        "parallel" => Some(37),
        "gold" => Some(11),
        "gann" => Some(12),
        "speed" => Some(13),
        "segment" => Some(25),
        "wave" => Some(28),
        "box" => Some(45),
        "percent" => Some(56),
        "goldprice" => Some(112),
        "triangle" => Some(46),
        "regression" => Some(53),
        "channel" => Some(54),
        "measure" => Some(55),
        "yunwarn" => Some(130),
        "vline" => Some(40),
        "arrowup" => Some(59),
        "arrowdown" => Some(62),
        "circle" => Some(122),
        "timespan" => Some(124),
        "pricespan" => Some(126),
        "period" => Some(14),
        "multiarc" => Some(31),
        "fiboperiod" => Some(32),
        "rect" => Some(45),
        "sine" => Some(51),
        "arc" => Some(52),
        "arrowleftdown" => Some(60),
        "arrowrightdown" => Some(61),
        "arrowleftup" => Some(63),
        "arrowrightup" => Some(64),
        "fiboexpand" => Some(65),
        "guide" => Some(71),
        "ellipse" => Some(98),
        "note" => Some(41),
        "pricenote" => Some(42),
        "fold" => Some(109),
        "solidcircle" => Some(120),
        "hollowcircle" => Some(121),
        "symmetry" => Some(128),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_types_match_lines_dll_strings() {
        assert_eq!(line_cname(9), "趋势线");
        assert_eq!(line_cname(39), "水平线");
        assert_eq!(line_cname(70), "射线");
        assert_eq!(line_cname(37), "通道线");
        assert_eq!(line_cname(1), "云趋势线");
        assert_eq!(kind_id("hline"), Some(39));
    }
}
