// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Reading the whole house after every connect.

use std::ops::ControlFlow;
use std::sync::Weak;

use tokio::time::sleep;

use super::house::{Rooms, Ticket};
use super::{HubEvent, Shared, State};
use crate::client::{Client, ConnectionState};
use crate::connection::describe_connected;
use crate::error::HaError;
use crate::registry::ServerConfig;

/// Reads the house, and keeps trying while the connection it was started for is up.
pub(super) async fn load(hub: Weak<Shared>, client: Client, epoch: u64) {
    let mut delay = client.options().reconnect_min_delay;

    loop {
        let Some(ticket) = begin(&hub, epoch) else {
            return;
        };
        match read(&hub, &client, epoch, ticket).await {
            ControlFlow::Break(()) => return,
            ControlFlow::Continue(error) => {
                log::error!("Could not load the Home Assistant snapshot: {error}");
                if !fail(&hub, epoch, ticket) {
                    return;
                }
            }
        }
        sleep(delay).await;
        delay = (delay * 2).min(client.options().reconnect_max_delay);
    }
}

/// Reads and applies one snapshot. `Continue` carries a failure worth trying again after.
async fn read(
    hub: &Weak<Shared>,
    client: &Client,
    epoch: u64,
    ticket: Ticket,
) -> ControlFlow<(), HaError> {
    let states = match client.get_states().await {
        Ok(states) => states,
        // The connection is gone, and the next one starts a load of its own.
        Err(HaError::Connection(_)) => return ControlFlow::Break(()),
        Err(error) => return ControlFlow::Continue(error),
    };
    let count = states.len();

    // Applied now rather than after the registries. Anything heard while those are being read is
    // newer than this, and writing over it left tiles Unavailable after a restart.
    let applied = with_current(hub, epoch, ticket, |_, state| {
        state.house.apply_states(states);
    });
    if applied.is_none() {
        return ControlFlow::Break(());
    }

    // The app can manage without any one of these, so each fails on its own. Asked for together,
    // they cost one round trip instead of five.
    let answers = tokio::try_join!(
        without(client.areas(), "areas"),
        without(client.floors(), "floors"),
        without(client.devices(), "devices"),
        without(client.entity_registry(), "the entity registry"),
        without(client.get_config(), "the server configuration"),
    );
    let Ok((areas, floors, devices, registry, config)) = answers else {
        return ControlFlow::Break(());
    };
    log::info!(
        "Loaded {count} entities, {} areas, {} devices.",
        areas.len(),
        devices.len()
    );

    let rooms = Rooms {
        areas,
        floors,
        devices: devices
            .into_iter()
            .map(|device| (device.id.clone(), device))
            .collect(),
        registry: registry
            .into_iter()
            .map(|entry| (entry.entity_id.clone(), entry))
            .collect(),
    };
    finish(hub, epoch, ticket, rooms, config);
    ControlFlow::Break(())
}

/// Falls back to nothing when a read is refused or times out, but not when the connection is gone.
async fn without<T: Default>(
    read: impl Future<Output = Result<T, HaError>>,
    what: &str,
) -> Result<T, HaError> {
    match read.await {
        Err(error) if !matches!(error, HaError::Connection(_)) => {
            log::warn!("Could not read {what} from Home Assistant; continuing without it: {error}");
            Ok(T::default())
        }
        answer => answer,
    }
}

fn begin(hub: &Weak<Shared>, epoch: u64) -> Option<Ticket> {
    let hub = hub.upgrade()?;
    let mut state = hub.lock();
    if state.epoch != epoch || state.status.state != ConnectionState::Connected {
        return None;
    }
    let ticket = state.house.begin_snapshot();
    hub.set_status(&mut state, |status| status.loading = true);
    Some(ticket)
}

fn finish(hub: &Weak<Shared>, epoch: u64, ticket: Ticket, rooms: Rooms, config: ServerConfig) {
    with_current(hub, epoch, ticket, |hub, state| {
        state.house.finish_snapshot(rooms);
        hub.set_status(state, |status| {
            // A failed attempt may have left its own message behind.
            status.message = describe_connected(status.server_version.as_deref());
            status.trouble = None;
            status.location_name = config.location_name;
            status.loading = false;
        });
        hub.emit(HubEvent::SnapshotReloaded);
    });
}

/// Returns whether there is any point in trying again.
fn fail(hub: &Weak<Shared>, epoch: u64, ticket: Ticket) -> bool {
    with_current(hub, epoch, ticket, |hub, state| {
        state.house.abandon_snapshot();
        hub.set_status(state, |status| {
            status.message =
                "Connected, but the entity list could not be read. Retrying shortly.".to_owned();
            status.trouble = Some("The entity list could not be read.".to_owned());
            status.loading = false;
        });
    })
    .is_some()
}

/// Runs `act` unless this load has been overtaken by another, or its connection replaced.
fn with_current<T>(
    hub: &Weak<Shared>,
    epoch: u64,
    ticket: Ticket,
    act: impl FnOnce(&Shared, &mut State) -> T,
) -> Option<T> {
    let hub = hub.upgrade()?;
    let mut state = hub.lock();
    (state.epoch == epoch && state.house.is_current(ticket)).then(|| act(&hub, &mut state))
}
