//! 收藏牌目录。图号对应 TTS 图集格位，副本数取自存档的实际牌堆。

use alloc::{format, string::String, vec::Vec};
use serde::{Deserialize, Serialize};

/// 同件数时，目录靠前的品类排在前面。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Family {
    Master,
    Knight,
    Greek,
    Egypt,
    Nordic,
}

pub(crate) const FAMILIES: [Family; 5] = [Master, Knight, Greek, Egypt, Nordic];
use Family::*;

impl Family {
    pub(crate) fn name(self) -> &'static str {
        ["大师名作", "欧洲骑士", "希腊神像", "埃及国宝", "北欧精灵"][self as usize]
    }
}

/// 牌角的五种拍卖标志，黑边另由失窃品规则处理。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Method {
    Open,
    Once,
    Sealed,
    Fixed,
    Double,
}
use Method::*;

impl Method {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Open => "公开竞价",
            Once => "优先承购",
            Sealed => "秘密竞标",
            Fixed => "一口价",
            Double => "联合拍卖",
        }
    }
}

/// 一种印刷牌面及其在桌面存档中的副本数。
pub(crate) struct Artwork {
    pub source: u16,
    pub name: &'static str,
    pub family: Family,
    pub method: Method,
    pub crowns: u8,
    pub stolen: bool,
    copies: u16,
}

impl Artwork {
    pub(crate) fn asset(&self) -> String {
        format!("art-{}", self.source)
    }
}

const fn art(
    source: u16,
    name: &'static str,
    family: Family,
    method: Method,
    crowns: u8,
    stolen: bool,
    copies: u16,
) -> Artwork {
    Artwork {
        source,
        name,
        family,
        method,
        crowns,
        stolen,
        copies,
    }
}

#[rustfmt::skip]
pub(crate) static CATALOG: [Artwork; 84] = [
    art(4700, "法老开信刀", Egypt, Open, 1, false, 1),
    art(4701, "贝斯持杖", Egypt, Double, 2, false, 1),
    art(4702, "彩陶花瓶", Egypt, Once, 2, false, 3),
    art(4703, "鸟神梳妆镜", Egypt, Once, 2, false, 1),
    art(4704, "双层珠宝盒", Egypt, Open, 3, false, 3),
    art(4705, "狮身人面像酒架", Egypt, Fixed, 4, false, 3),
    art(4706, "浪漫高脚杯", Nordic, Fixed, 2, false, 3),
    art(4707, "浪漫荷花盘", Nordic, Fixed, 3, false, 3),
    art(4708, "郁金香烛台", Nordic, Once, 2, false, 1),
    art(4709, "法老艳后棋", Egypt, Sealed, 2, true, 1),
    art(4710, "狮身人面像烟灰缸", Egypt, Fixed, 1, false, 1),
    art(4711, "埃及金字塔首饰盒", Egypt, Double, 1, false, 1),
    art(4712, "猴子珠宝盒", Egypt, Open, 3, false, 3),
    art(4713, "图坦卡蒙面具烟灰缸", Egypt, Sealed, 4, true, 1),
    art(4714, "埃及华扇", Egypt, Double, 3, false, 3),
    art(4715, "美女海伦", Nordic, Fixed, 5, false, 3),
    art(4716, "少女坐花盘", Nordic, Sealed, 3, true, 1),
    art(4717, "大花瓶", Nordic, Open, 3, false, 3),
    art(4718, "阿努比斯烟灰缸", Egypt, Fixed, 1, false, 1),
    art(4719, "冥想人座钟", Egypt, Once, 2, false, 3),
    art(4720, "鹰神华扇", Egypt, Open, 1, false, 1),
    art(4721, "伊西斯珠宝盒", Egypt, Sealed, 4, false, 3),
    art(4722, "法老与艳后", Egypt, Double, 3, false, 3),
    art(4723, "埃及首饰盒", Egypt, Once, 5, false, 3),
    art(4724, "少女挂镜", Nordic, Once, 4, false, 3),
    art(4725, "精灵烛台", Nordic, Double, 4, false, 3),
    art(4726, "精灵珠宝盒", Nordic, Double, 3, false, 3),
    art(4727, "勇气号飞机", Master, Once, 1, false, 1),
    art(4728, "公交车", Master, Open, 1, false, 1),
    art(4729, "宝马三轮车", Master, Sealed, 1, true, 1),
    art(4730, "F1赛车", Master, Sealed, 3, true, 1),
    art(4731, "警车", Master, Double, 3, false, 3),
    art(4732, "劳斯莱斯", Master, Open, 3, false, 3),
    art(4733, "郁金香烛台", Nordic, Fixed, 1, false, 1),
    art(4734, "孔雀公主手镜", Nordic, Open, 1, false, 1),
    art(4735, "孔雀公主珠宝盒", Nordic, Open, 2, false, 3),
    art(4736, "吉普车", Master, Sealed, 2, false, 1),
    art(4737, "商务人士", Master, Sealed, 2, false, 1),
    art(4738, "手挤的牙膏敞篷车", Master, Double, 1, false, 1),
    art(4739, "汽车修理场", Master, Once, 5, false, 3),
    art(4740, "夏日的高尔夫球车", Master, Once, 4, false, 3),
    art(4741, "大懒虫", Master, Fixed, 4, false, 3),
    art(4742, "荷花烛座", Nordic, Open, 1, false, 1),
    art(4743, "双蝶烛台", Nordic, Double, 2, false, 1),
    art(4744, "荷花仙子烛台", Nordic, Sealed, 2, false, 3),
    art(4745, "消防车", Master, Fixed, 3, false, 3),
    art(4746, "女高尔夫球手", Master, Fixed, 2, false, 3),
    art(4747, "幸福婚车", Master, Open, 2, false, 3),
    art(4751, "精灵公主珠宝盒", Nordic, Sealed, 1, false, 1),
    art(4752, "少女开花盘", Nordic, Once, 1, false, 1),
    art(4753, "海贝纸巾架", Nordic, Sealed, 1, true, 1),
    art(4800, "查理五世", Knight, Open, 3, false, 3),
    art(4801, "奥斯曼大帝", Knight, Fixed, 3, false, 3),
    art(4802, "比武盔甲", Knight, Double, 3, false, 3),
    art(4803, "哥特式盔甲", Knight, Once, 1, false, 1),
    art(4804, "亨利五世", Knight, Fixed, 1, false, 1),
    art(4805, "亨利七世", Knight, Fixed, 1, false, 1),
    art(4806, "唐·胡安", Knight, Open, 5, false, 3),
    art(4807, "矛枪盔甲", Knight, Sealed, 4, false, 3),
    art(4808, "维京骑士", Knight, Double, 4, false, 3),
    art(4809, "腓力二世", Knight, Open, 2, false, 3),
    art(4810, "费利普二世", Knight, Sealed, 2, true, 1),
    art(4811, "圣女贞德", Knight, Sealed, 1, false, 1),
    art(4813, "圣乔治屠龙", Knight, Open, 5, false, 3),
    art(4815, "骑游比武盔甲", Knight, Sealed, 3, true, 1),
    art(4816, "腓力四世", Knight, Once, 2, false, 1),
    art(4817, "突厥帝国骑兵", Knight, Once, 2, false, 1),
    art(4818, "缪斯三女神", Greek, Double, 3, false, 3),
    art(4819, "战神马车", Greek, Fixed, 3, false, 3),
    art(4820, "金碧伦加冕皇后", Greek, Once, 2, false, 3),
    art(4821, "屋大维像", Greek, Open, 1, false, 1),
    art(4822, "月桂树女神", Greek, Double, 1, false, 1),
    art(4823, "最后的晚餐", Greek, Open, 1, false, 1),
    art(4824, "爱神之吻", Greek, Fixed, 4, false, 3),
    art(4825, "海神波塞冬", Greek, Open, 3, false, 3),
    art(4826, "宝琳娜公主卧像", Greek, Double, 3, false, 3),
    art(4827, "胜利女神", Greek, Double, 2, false, 1),
    art(4828, "基督十字架", Greek, Sealed, 1, true, 1),
    art(4829, "公平女神", Greek, Sealed, 1, false, 1),
    art(4831, "马赛曲", Greek, Once, 5, false, 3),
    art(4832, "丰收女神", Greek, Fixed, 4, false, 3),
    art(4833, "财富女神", Greek, Sealed, 2, true, 1),
    art(4834, "阿武罗与大天使", Greek, Once, 2, false, 1),
    art(4835, "达拉斯仕女图", Greek, Open, 2, false, 3),
];

/// 同一印刷图可有多个物理实例。手牌键仅向持牌人下发。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Card(pub u16);

impl Card {
    pub(crate) fn art(self) -> &'static Artwork {
        &CATALOG[self.0 as usize % CATALOG.len()]
    }
    pub(crate) fn key(self) -> String {
        format!("hand-card-{:03}", self.0)
    }
}

pub(crate) fn deck(printed: bool) -> Vec<Card> {
    CATALOG
        .iter()
        .enumerate()
        .flat_map(|(index, art)| {
            let copies = if printed { 1 } else { art.copies };
            (0..copies).map(move |copy| Card(index as u16 + CATALOG.len() as u16 * copy))
        })
        .collect()
}
