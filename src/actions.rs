//! 动作、拍卖与交割。报价区间和可搭拍的牌同时用于操作栏、权威校验与超时兜底。

use crate::{
    cards::{Card, Method},
    state::{Board, Mode, Stage, private_event, public_event},
};
use alloc::{format, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

pub(crate) enum Choice {
    Consign(Vec<Card>),
    Pair(Vec<Card>),
    Raise(u32, u32),
    Price(u32),
    Seal(u32, u32),
    Pass,
    Buy,
    Next,
}

pub(crate) enum Decision {
    List(Card),
    Raise(u32),
    Price(u32),
    Seal(u32),
    Pass,
    Buy,
    Next,
}

impl Choice {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Consign(_) => "consign",
            Self::Pair(_) => "pair",
            Self::Raise(..) => "raise",
            Self::Price(_) => "set_price",
            Self::Seal(..) => "seal",
            Self::Pass => "pass",
            Self::Buy => "buy",
            Self::Next => "next_round",
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Consign(_) => "送拍藏品",
            Self::Pair(_) => "加入同色藏品",
            Self::Raise(..) => "加价（万）",
            Self::Price(_) => "开一口价（万）",
            Self::Seal(..) => "提交暗标（万）",
            Self::Pass => "放弃本次机会",
            Self::Buy => "按标价买下",
            Self::Next => "开启下一轮",
        }
    }

    fn field(&self) -> Option<&'static str> {
        match self {
            Self::Consign(_) | Self::Pair(_) => Some("card_id"),
            Self::Price(_) | Self::Raise(..) | Self::Seal(..) => Some("amount"),
            _ => None,
        }
    }

    fn bounds(&self) -> Option<(u32, u32)> {
        match self {
            Self::Raise(a, b) | Self::Seal(a, b) => Some((*a, *b)),
            Self::Price(b) => Some((0, *b)),
            _ => None,
        }
    }

    pub fn descriptor(&self) -> AllowedAction {
        let mut properties = serde_json::Map::new();
        let mut required = vec![];
        if let Some(field) = self.field() {
            let schema = match self {
                Self::Consign(cards) | Self::Pair(cards) => {
                    let options = cards
                        .iter()
                        .map(|c| {
                            let art = c.art();
                            let title = format!(
                                "{}（{} · {}冠 · {}{}）",
                                art.name,
                                art.family.name(),
                                art.crowns,
                                art.method.label(),
                                if art.stolen { " · 失窃" } else { "" }
                            );
                            json!({"const": c.key(), "title": title})
                        })
                        .collect::<Vec<_>>();
                    json!({"type":"string","title":"选择手牌","oneOf":options})
                }
                _ => {
                    let (min, max) = self.bounds().expect("金额动作有合法区间");
                    json!({"type":"integer","title":format!("金额（{min} 至 {max} 万）"),"minimum":min,"maximum":max})
                }
            };
            properties.insert(field.into(), schema);
            required.push(field);
        }
        AllowedAction {
            action_type: self.id().into(),
            label: self.label().into(),
            payload_schema: json!({"type":"object","required":required,"properties":properties,"additionalProperties":false}),
        }
    }

    fn payload(&self) -> Value {
        match self {
            Self::Consign(cards) | Self::Pair(cards) => json!({"card_id":cards[0].key()}),
            _ => self
                .bounds()
                .map_or_else(|| json!({}), |(min, _)| json!({"amount":min})),
        }
    }

    fn parse(&self, payload: &Value) -> Result<Decision, &'static str> {
        let fields = payload.as_object().ok_or("动作载荷必须是对象")?;
        if fields.len() != usize::from(self.field().is_some())
            || self.field().is_some_and(|key| !fields.contains_key(key))
        {
            return Err("动作字段与拍卖阶段不符");
        }
        match self {
            Self::Consign(cards) | Self::Pair(cards) => cards
                .iter()
                .copied()
                .find(|c| Some(c.key().as_str()) == payload["card_id"].as_str())
                .map(Decision::List)
                .ok_or("请选择本人可送拍的牌；搭拍须为同色、非联合、非黑边牌"),
            Self::Pass => Ok(Decision::Pass),
            Self::Buy => Ok(Decision::Buy),
            Self::Next => Ok(Decision::Next),
            _ => {
                let amount = payload["amount"]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or("金额须为非负整数，单位为万")?;
                let (min, max) = self.bounds().expect("金额动作有合法区间");
                if !(min..=max).contains(&amount) {
                    return Err("金额超出当前合法区间或本人现金不足");
                }
                Ok(match self {
                    Self::Raise(..) => Decision::Raise(amount),
                    Self::Price(_) => Decision::Price(amount),
                    _ => Decision::Seal(amount),
                })
            }
        }
    }
}

impl Board {
    pub fn stolen_lot(&self) -> bool {
        self.lot.first().is_some_and(|card| card.art().stolen)
    }

    pub fn choices(&self, index: usize) -> Vec<Choice> {
        if self.stage == Stage::Finished {
            return vec![];
        }
        if matches!(self.stage, Stage::Open | Stage::Sealed) {
            if self.responses[index].is_some() || (self.stolen_lot() && index == self.seller) {
                return vec![];
            }
        } else if index != self.turn {
            return vec![];
        }

        let cash = self.cash[index];
        match self.stage {
            Stage::Consign => vec![Choice::Consign(self.hands[index].clone())],
            Stage::Pair => {
                let family = self.lot[0].art().family;
                let options = self.hands[index]
                    .iter()
                    .copied()
                    .filter(|card| {
                        let art = card.art();
                        art.family == family && art.method != Method::Double && !art.stolen
                    })
                    .collect::<Vec<_>>();
                let mut choices = vec![];
                if !options.is_empty() {
                    choices.push(Choice::Pair(options));
                }
                choices.push(Choice::Pass);
                choices
            }
            Stage::Open | Stage::Once => {
                let mut choices = vec![Choice::Pass];
                if cash > self.price {
                    choices.push(Choice::Raise(self.price + 1, cash));
                }
                choices
            }
            Stage::Price => vec![Choice::Price(cash)],
            Stage::Buy => {
                let mut choices = vec![Choice::Pass];
                if cash >= self.price {
                    choices.push(Choice::Buy);
                }
                choices
            }
            Stage::Sealed => vec![Choice::Seal(u32::from(self.stolen_lot() && cash > 0), cash)],
            Stage::RoundEnd => vec![Choice::Next],
            Stage::Finished => vec![],
        }
    }

    pub fn decide(
        &self,
        actor: &str,
        action: &GameAction,
    ) -> Result<(usize, Decision), &'static str> {
        let i = self.seat(actor).ok_or("只有参战席位可以行动")?;
        let offer = self
            .choices(i)
            .into_iter()
            .find(|c| c.id() == action.action_type)
            .ok_or("本席此时不能执行该动作")?;
        Ok((i, offer.parse(&action.payload)?))
    }

    pub fn fallback(&self, actor: &str) -> Option<GameAction> {
        let choices = self.choices(self.seat(actor)?);
        let choice = choices.first()?;
        Some(GameAction {
            action_type: choice.id().into(),
            payload: choice.payload(),
            client_req_id: None,
            expected_phase_seq: None,
        })
    }

    pub fn apply(
        &mut self,
        seat: usize,
        decision: Decision,
        events: &mut Vec<NewEvent>,
    ) {
        match decision {
            Decision::List(card) => self.list(seat, card, events),
            Decision::Next => {
                self.round += 1;
                self.start_round(events);
            }
            Decision::Seal(amount) => self.seal(seat, amount, events),
            Decision::Price(amount) => {
                self.price = amount;
                self.stage = Stage::Buy;
                self.turn = self.next(seat);
                events.push(public_event(
                    "price_set",
                    Some(&self.seats[seat].actor_id),
                    json!({"amount":amount}),
                ));
            }
            Decision::Buy => self.sale(seat, self.price, false, events),
            Decision::Raise(amount) => {
                self.price = amount;
                self.leader = Some(seat);
                events.push(public_event(
                    "bid_raised",
                    Some(&self.seats[seat].actor_id),
                    json!({"amount":amount}),
                ));
                if self.stage == Stage::Open {
                    // 每次加价重新开放所有其他人的竞价资格；之前的停叫不跨价格生效。
                    self.responses.fill(None);
                    self.responses[seat] = Some(amount);
                } else {
                    self.next_once(seat, events);
                }
            }
            Decision::Pass => {
                events.push(public_event(
                    "passed",
                    Some(&self.seats[seat].actor_id),
                    json!({}),
                ));
                let next = self.next(seat);
                match self.stage {
                    Stage::Pair if next == self.original => {
                        self.sale(self.original, 0, false, events)
                    }
                    Stage::Buy if next == self.seller => {
                        self.sale(self.seller, self.price, false, events)
                    }
                    Stage::Once => self.next_once(seat, events),
                    Stage::Open => {
                        self.responses[seat] = Some(0);
                        if self.responses.iter().all(Option::is_some) {
                            self.sale(
                                self.leader.unwrap_or(self.seller),
                                self.price,
                                false,
                                events,
                            );
                        }
                    }
                    _ => self.turn = next,
                }
            }
        }
    }

    fn list(&mut self, seat: usize, card: Card, events: &mut Vec<NewEvent>) {
        let position = self.hands[seat]
            .iter()
            .position(|c| *c == card)
            .expect("已校验送拍手牌");
        self.hands[seat].remove(position);
        self.seller = seat;
        let slot = self.lot.len();
        self.lot.push(card);
        let art = card.art();
        self.counts[art.family as usize] += 1;
        let actor = &self.seats[seat].actor_id;
        events.push(private_event(
            "consignment_tracked",
            actor,
            json!({"card_id":card.key()}),
        ));
        events.push(public_event(
            "listed",
            Some(actor),
            json!({"asset":art.asset(),"name":art.name,"slot":slot}),
        ));
        if self.counts[art.family as usize] == 6 || self.hands.iter().all(Vec::is_empty) {
            self.close_round(self.next(seat), events);
            return;
        }
        self.turn = match art.method {
            Method::Once => self.next(seat),
            _ => seat,
        };
        self.stage = match art.method {
            Method::Open => Stage::Open,
            Method::Fixed => Stage::Price,
            Method::Once => Stage::Once,
            Method::Double => Stage::Pair,
            Method::Sealed => Stage::Sealed,
        };
    }

    fn next_once(&mut self, seat: usize, events: &mut Vec<NewEvent>) {
        if seat == self.seller {
            self.sale(
                self.leader.unwrap_or(self.seller),
                self.price,
                false,
                events,
            );
        } else {
            self.turn = self.next(seat);
        }
    }

    fn seal(&mut self, seat: usize, amount: u32, events: &mut Vec<NewEvent>) {
        self.responses[seat] = Some(amount);
        events.push(private_event(
            "bid_sealed",
            &self.seats[seat].actor_id,
            json!({"amount":amount}),
        ));
        let stolen = self.stolen_lot();
        let n = self.seats.len();
        // 排序从裁定平手的首席开始，与密封报价抵达服务器的次序无关。
        let first = if !stolen && self.mode == Mode::Book {
            self.seller
        } else {
            self.next(self.seller)
        };
        let bidders = (0..n)
            .map(|i| (first + i) % n)
            .filter(|&i| !stolen || i != self.seller)
            .collect::<Vec<_>>();
        if bidders.iter().any(|&i| self.responses[i].is_none()) {
            return;
        }
        let mut winner = bidders[0];
        let mut winning_bid = self.responses[winner].unwrap();
        let mut revealed = Vec::new();
        for &i in &bidders {
            let bid = self.responses[i].unwrap();
            revealed.push(json!({"actor_id":self.seats[i].actor_id,"amount":bid}));
            if (stolen && bid < winning_bid) || (!stolen && bid > winning_bid) {
                winner = i;
                winning_bid = bid;
            }
        }
        if !stolen && winning_bid == 0 {
            winner = self.seller;
        }
        events.push(public_event("bids_revealed",None,json!({"bids":revealed,"winner":self.seats[winner].actor_id,"amount":winning_bid,"stolen":stolen})));
        let bank_only = stolen || self.mode != Mode::Book;
        if bank_only {
            for &i in &bidders {
                if !stolen || i != winner {
                    self.cash[i] -= self.responses[i].unwrap();
                }
            }
        }
        self.sale(winner, winning_bid, bank_only, events);
        let bids = bidders
            .iter()
            .zip(&revealed)
            .map(|(&i, r)| format!("{} {} 万", self.seats[i].display_name, r["amount"]))
            .collect::<Vec<_>>();
        self.last.push_str(&format!(" 开标：{}。", bids.join("、")));
    }

    /// 联合拍卖的两份佣金分别归出牌人。买家应得的自己那份交银行，余数归新主持人的那一份。
    fn sale(&mut self, buyer: usize, price: u32, bank_only: bool, events: &mut Vec<NewEvent>) {
        if !bank_only {
            self.cash[buyer] -= price;
            let original_share = if self.original != self.seller {
                price / 2
            } else {
                0
            };
            if self.original != buyer {
                self.cash[self.original] += original_share;
            }
            if self.seller != buyer {
                self.cash[self.seller] += price - original_share;
            }
        }
        let stolen = self.stolen_lot();
        let titles = self
            .lot
            .iter()
            .map(|c| c.art().name)
            .collect::<Vec<_>>()
            .join("、");
        let who = &self.seats[buyer].display_name;
        self.last = if stolen {
            format!("{who} 以最低暗标 {price} 万收下失窃品《{titles}》，收回自己的出价。")
        } else {
            format!("{who} 以 {price} 万得标《{titles}》。")
        };
        if bank_only {
            self.last.push_str(if stolen { "其余竞标者按各自报价付给银行。" }
                else { "所有竞标者按各自报价付给银行。" });
        } else if price > 0 {
            let recipient = |i: usize| if i == buyer { "银行" } else { self.seats[i].display_name.as_str() };
            if self.original != self.seller {
                self.last.push_str(&format!("{}收 {} 万，{}收 {} 万。",
                    recipient(self.original), price / 2, recipient(self.seller), price - price / 2));
            } else {
                self.last.push_str(&format!("{}收 {price} 万。", recipient(self.seller)));
            }
        }
        let base = self.gallery[buyer].len();
        let assets = self.lot.iter().map(|c| c.art().asset()).collect::<Vec<_>>();
        self.gallery[buyer].append(&mut self.lot);
        events.push(public_event("sale",Some(&self.seats[buyer].actor_id),json!({"assets":assets,"gallery_offset":base,"amount":price,"stolen":stolen,"summary":self.last})));
        self.next_consignor(self.next(self.seller), events);
    }
}
