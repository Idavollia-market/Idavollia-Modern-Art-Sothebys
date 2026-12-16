//! 送拍与落槌的桌面演出，只读取宿主已裁剪的本步事件。

use alloc::format;
use plugin_sdk::{CueBuilder, PresentationBuilder, abi::*};

pub(crate) fn project(viewer: &ViewerContext, events: &[GameEvent]) -> Option<Presentation> {
    let mut show = PresentationBuilder::new(format!("auction-{}", events.last()?.seq));
    for event in events {
        match event.event_type.as_str() {
            "listed" => {
                let actor = event.actor_id.as_deref()?;
                let asset = event.payload["asset"].as_str()?;
                let slot = event.payload["slot"].as_u64()?;
                let origin = if viewer.access == ViewerAccess::Player && viewer.viewer_id == actor {
                    events
                        .iter()
                        .filter(|e| {
                            e.event_type == "consignment_tracked"
                                && e.actor_id.as_deref() == Some(actor)
                        })
                        .find_map(|e| e.payload["card_id"].as_str())
                        .map(BoardAnchor::instance)
                } else {
                    None
                };
                let label = event.payload["name"].as_str().map(Into::into);
                show.push(
                    CueBuilder::new(MotionKind::Move)
                        .from(origin.unwrap_or_else(|| BoardAnchor::seat(actor)))
                        .to(BoardAnchor::instance(format!("lot:{slot}")))
                        .subject(MotionSubject::asset(asset, label))
                        .face(CardFace::Up),
                )
                .next_group();
            }
            "sale" => {
                let buyer = event.actor_id.as_deref()?;
                let offset = event.payload["gallery_offset"].as_u64()?;
                for (slot, asset) in event.payload["assets"].as_array()?.iter().enumerate() {
                    show.push(
                        CueBuilder::new(MotionKind::Move)
                            .from(BoardAnchor::instance(format!("lot:{slot}")))
                            .to(BoardAnchor::instance(format!(
                                "gallery:{buyer}:{}",
                                offset + slot as u64
                            )))
                            .subject(MotionSubject::asset(asset.as_str()?, None))
                            .face(CardFace::Up),
                    );
                }
                show.next_group();
            }
            "market_closed" => {
                show.push(
                    CueBuilder::new(MotionKind::Highlight)
                        .to(BoardAnchor::pile("market"))
                        .result("本轮封盘"),
                )
                .next_group();
            }
            _ => {}
        }
    }
    show.build()
}
