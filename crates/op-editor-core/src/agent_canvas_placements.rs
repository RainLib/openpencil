use super::{CURSOR_FLIGHT_LEAD_MS, REGISTRY, REVEAL_STAGGER_MS};

/// Append a committed chat drawing step to the current cursor timeline.
/// Writes are acknowledged independently of the visual flight and reveal.
pub fn queue_canvas_placements(epoch: u64, now_ms: u64, layers: Vec<(String, bool)>) {
    let mut indicators = REGISTRY.lock().unwrap();
    if indicators.epoch != epoch || !indicators.run_active || layers.is_empty() {
        return;
    }
    let Some(agent) = indicators.cursor_agent.clone() else {
        return;
    };
    let lead = now_ms.saturating_add(CURSOR_FLIGHT_LEAD_MS);
    let mut start = indicators
        .reveals
        .values()
        .copied()
        .max()
        .map_or(lead, |tail| {
            lead.max(tail.saturating_add(REVEAL_STAGGER_MS))
        });
    for (id, root_frame) in layers {
        if root_frame {
            indicators
                .frames
                .entry(id.clone())
                .or_insert_with(|| agent.clone());
        }
        indicators.reveals.insert(id, start);
        start = start.saturating_add(REVEAL_STAGGER_MS);
    }
}
