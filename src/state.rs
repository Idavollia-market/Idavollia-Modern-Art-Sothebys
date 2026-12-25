//! 拍卖会账本。维护发牌、公开行情、委托关系与四轮兑现。

use crate::cards::{Card, FAMILIES, deck};
use alloc::{format, string::String, vec, vec::Vec};
use plugin_sdk::{PluginRng, abi::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// 存档桌规与印刷手册对发牌和暗标付款有不同约定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mode {
    Table,
    Book,
    Gala,
}

impl Mode {
    pub fn options(players: usize) -> Vec<Self> {
        let mut modes = Vec::new();
        if players <= 8 {
            modes.extend([Self::Table, Self::Book]);
        }
        if players >= 7 {
            modes.push(Self::Gala);
        }
        modes
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Book => "book",
            Self::Gala => "gala",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Table => "存档桌规",
            Self::Book => "印刷手册",
            Self::Gala => "大拍卖",
        }
    }

    /// 手册取第 2 页人数表，确保整场发牌数在 84 张实体牌以内。
    pub fn deal_count(self, players: usize, round: u32) -> usize {
        if self == Self::Gala {
            return if round == 1 {
                [20, 17, 15, 14][players - 7]
            } else {
                0
            };
        }
        match round {
            1 if self == Self::Book && players == 8 => 6,
            1 => [11, 10, 10, 8, 8, 8][players - 3],
            2 | 3 => [8, 5, 3, 3, 2, 2][players - 3],
            _ => 0,
        }
    }
}

/// 一次拍卖可能需要委托人、搭拍人和多个买家分别响应。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Stage {
    Consign,
    Pair,
    Open,
    Once,
    Price,
    Buy,
    Sealed,
    RoundEnd,
    Finished,
}

impl Stage {
    pub fn id(self) -> &'static str {
        match self {
            Self::Consign => "consign",
            Self::Pair => "pair",
            Self::Open => "open",
            Self::Once => "once",
            Self::Price => "price",
            Self::Buy => "buy",
            Self::Sealed => "sealed",
            Self::RoundEnd => "round_end",
            Self::Finished => "finished",
        }
    }
}

/// 状态只在 WASM 与宿主引擎之间传递。各权限视图由投影模块分别生成。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Board {
    pub room_id: String,
    pub seats: Vec<PlayerSeatView>,
    pub stage: Stage,
    pub mode: Mode,
    pub round: u32,
    pub turn: usize,
    pub original: usize,
    pub seller: usize,
    pub deck: Vec<Card>,
    pub hands: Vec<Vec<Card>>,
    pub cash: Vec<u32>,
    /// 仅供本席核对封盘前后余额。旧存档缺失时省略。
    #[serde(default)]
    pub before_close: Vec<u32>,
    pub gallery: Vec<Vec<Card>>,
    pub counts: [u8; 5],
    pub awards: Vec<[u32; 5]>,
    pub lot: Vec<Card>,
    pub price: u32,
    pub leader: Option<usize>,
    pub responses: Vec<Option<u32>>,
    pub last: String,
}

pub(crate) fn public_event(kind: &str, actor: Option<&str>, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: actor.map(Into::into),
        payload,
        visibility: VisibilityScope::Public,
    }
}

pub(crate) fn private_event(kind: &str, actor: &str, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: Some(actor.into()),
        payload,
        visibility: VisibilityScope::Players {
            targets: vec![actor.into()],
        },
    }
}

impl Board {
    pub fn new(room_id: String, seats: Vec<PlayerSeatView>) -> Self {
        let n = seats.len();
        Self {
            room_id,
            seats,
            mode: Mode::options(n)[0],
            stage: Stage::Consign,
            round: 1,
            turn: 0,
            original: 0,
            seller: 0,
            deck: Vec::new(),
            hands: vec![vec![]; n],
            cash: vec![150; n],
            before_close: Vec::new(),
            gallery: vec![vec![]; n],
            counts: [0; 5],
            awards: vec![],
            lot: vec![],
            price: 0,
            leader: None,
            responses: vec![None; n],
            last: String::new(),
        }
    }

    pub fn decode(data: Value) -> Result<Self, AbiError> {
        serde_json::from_value(data)
            .map_err(|_| AbiError::new("invalid_state", "拍卖会账本无法读取"))
    }

    pub fn encode(&self) -> Result<Value, AbiError> {
        serde_json::to_value(self).map_err(|_| AbiError::new("invalid_state", "拍卖会账本无法保存"))
    }

    pub fn seat(&self, actor: &str) -> Option<usize> {
        self.seats.iter().position(|s| s.actor_id == actor)
    }

    pub fn next(&self, seat: usize) -> usize {
        (seat + 1) % self.seats.len()
    }

    pub fn phase(&self) -> Phase {
        let floor_mode = match self.stage {
            Stage::Open => FloorMode::OpenFloor,
            Stage::Sealed => FloorMode::Concurrent,
            _ => FloorMode::Sequential,
        };
        let sequential = floor_mode == FloorMode::Sequential && self.stage != Stage::Finished;
        Phase {
            name: self.stage.id().into(),
            round_num: self.round,
            floor_mode,
            active_speaker_id: sequential.then(|| self.seats[self.turn].actor_id.clone()),
        }
    }

    pub fn start(&mut self, mode: Mode, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        self.mode = mode;
        self.deck = deck(mode == Mode::Book);
        rng.shuffle(&mut self.deck);
        self.turn = rng.gen_range_usize(0..self.seats.len());
        self.start_round(events);
    }

    pub fn start_round(&mut self, events: &mut Vec<NewEvent>) {
        let count = self.mode.deal_count(self.seats.len(), self.round);
        for hand in &mut self.gallery {
            hand.clear();
        }
        self.before_close.clear();
        self.counts = [0; 5];
        self.lot.clear();
        for _ in 0..count {
            for hand in &mut self.hands {
                hand.push(self.deck.pop().expect("所选规则的牌库足够发完三轮"));
            }
        }
        self.last = format!("第 {} 轮开拍，每席补入 {} 张。", self.round, count);
        events.push(public_event(
            "round_opened",
            None,
            json!({"round":self.round,"deal":count,"mode":self.mode.id(),"summary":self.mode.label()}),
        ));
        self.next_consignor(self.turn, events);
    }

    pub fn next_consignor(&mut self, first: usize, events: &mut Vec<NewEvent>) {
        self.leader = None;
        self.price = 0;
        self.responses.fill(None);
        let n = self.seats.len();
        if let Some(index) = (0..n)
            .map(|i| (first + i) % n)
            .find(|&i| !self.hands[i].is_empty())
        {
            self.turn = index;
            self.seller = index;
            self.original = index;
            self.stage = Stage::Consign;
        } else {
            self.close_round(first, events);
        }
    }

    pub fn total_prices(&self) -> [u32; 5] {
        let mut prices = [0; 5];
        for awards in &self.awards {
            for (sum, increment) in prices.iter_mut().zip(awards) {
                *sum += increment;
            }
        }
        prices
    }

    /// 先确定本轮前三，再用历轮累计单价乘皇冠数。罚款与全部藏品收入合并后以零为下限。
    pub fn close_round(&mut self, next_host: usize, events: &mut Vec<NewEvent>) {
        let mut order = [0usize, 1, 2, 3, 4];
        order.sort_by_key(|&i| (core::cmp::Reverse(self.counts[i]), i));
        let mut awards = [0u32; 5];
        for (&family, increment) in order.iter().zip([30, 20, 10]) {
            if self.counts[family] > 0 {
                awards[family] = increment;
            }
        }
        self.awards.push(awards);
        let prices = self.total_prices();
        self.before_close.clone_from(&self.cash);
        for (cash, gallery) in self.cash.iter_mut().zip(&self.gallery) {
            let mut balance = i64::from(*cash);
            for card in gallery {
                let art = card.art();
                let family = art.family as usize;
                if awards[family] != 0 {
                    let value = i64::from(prices[family]) * i64::from(art.crowns);
                    balance += if art.stolen { -value } else { value };
                }
            }
            *cash = balance.max(0) as u32;
        }
        let result = order
            .iter()
            .filter(|&&i| awards[i] > 0)
            .map(|&i| format!("{} {} 万/冠", FAMILIES[i].name(), prices[i]))
            .collect::<Vec<_>>();
        self.last = format!(
            "第 {} 轮兑现：{}。",
            self.round,
            if result.is_empty() {
                "本轮无拍品".into()
            } else {
                result.join("、")
            }
        );
        self.responses.fill(None);
        self.price = 0;
        self.leader = None;
        self.turn = next_host;
        self.stage = if self.round == 4 {
            Stage::Finished
        } else {
            Stage::RoundEnd
        };
        events.push(public_event(
            "market_closed",
            None,
            json!({"round":self.round,"awards":awards,"prices":prices,"summary":self.last}),
        ));
    }

    pub fn victory(&self) -> Option<VictoryResult> {
        if self.stage != Stage::Finished {
            return None;
        }
        let maximum = *self.cash.iter().max()?;
        let winners: Vec<_> = self
            .seats
            .iter()
            .zip(&self.cash)
            .filter(|(_, cash)| **cash == maximum)
            .map(|(seat, _)| seat)
            .collect();
        let names = winners
            .iter()
            .map(|s| s.display_name.as_str())
            .collect::<Vec<_>>()
            .join("、");
        Some(VictoryResult {
            winning_teams: vec![],
            winner_ids: winners.iter().map(|s| s.actor_id.clone()).collect(),
            reason: "most_cash".into(),
            summary: format!("四轮拍卖结束，{names} 以 {maximum} 万现金获胜。"),
        })
    }
}
