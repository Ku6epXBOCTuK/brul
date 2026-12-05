#[brul::attach(
    events(Click),
    raw_events(Ime),
    update = state_probe_update,
    event = state_probe_event,
    cleanup = state_probe_cleanup
)]
pub fn state_probe(
    ctx: &brul::CapabilityContext,
    amount: f64,
) -> Result<StateProbe, brul::ViewError> {
    let _ = (ctx, amount);
    Ok(StateProbe)
}

pub struct StateProbe;
