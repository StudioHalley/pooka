"""Les PC pooka : trouvés parmi les appareils de `mobile_app`, et ce que partagent leurs entités."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from homeassistant.config_entries import ConfigEntry
from homeassistant.const import STATE_UNAVAILABLE, STATE_UNKNOWN
from homeassistant.core import Event, HomeAssistant, State, callback
from homeassistant.helpers import device_registry as dr, entity_registry as er
from homeassistant.helpers.entity import Entity
from homeassistant.helpers.event import async_track_state_change_event
from homeassistant.util import slugify

DOMAIN = "pooka"
MOBILE_APP = "mobile_app"
# `app_id` de l'enregistrement de Pooka (voir companion.rs dans le plugin).
APP_ID = "com.studiohalley.pooka"
# `unique_id` du capteur « Media » dans Pooka ; `mobile_app` le préfixe du webhook.
MEDIA_SENSOR = "media"
# États du capteur où le PC n'obéit pas : Pooka arrêté (`off`), ou capteur pas encore lu.
GONE = ("off", STATE_UNAVAILABLE, STATE_UNKNOWN)


@dataclass(frozen=True)
class Pc:
    """Un PC pooka : son entrée `mobile_app`, son appareil, et l'entité de son capteur « Media »."""

    entry: ConfigEntry
    sensor: str
    device: dr.DeviceEntry | None


def find_pcs(hass: HomeAssistant) -> list[Pc]:
    """Les PC pooka qui ont le capteur « Media » (réglage `remote_control` du plugin)."""
    registry = er.async_get(hass)
    devices = dr.async_get(hass)
    pcs = []
    for entry in hass.config_entries.async_entries(MOBILE_APP):
        if entry.data.get("app_id") != APP_ID:
            continue
        sensor = next(
            (
                e.entity_id
                for e in er.async_entries_for_config_entry(registry, entry.entry_id)
                if e.domain == "sensor" and e.unique_id.endswith(f"_{MEDIA_SENSOR}")
            ),
            None,
        )
        if sensor is not None:
            device = next(iter(dr.async_entries_for_config_entry(devices, entry.entry_id)), None)
            pcs.append(Pc(entry, sensor, device))
    return pcs


def track_pcs(hass: HomeAssistant, entry: ConfigEntry, add: Callable[[Pc], None]) -> None:
    """Appelle `add` pour chaque PC, tout de suite, puis pour chaque nouveau (capteur déclaré
    plus tard : contrôle du PC activé, PC ajouté)."""
    known: set[str] = set()

    @callback
    def scan() -> None:
        for pc in find_pcs(hass):
            if pc.entry.entry_id not in known:
                known.add(pc.entry.entry_id)
                add(pc)

    @callback
    def registry_updated(event: Event[er.EventEntityRegistryUpdatedData]) -> None:
        if event.data["action"] == "create" and event.data["entity_id"].startswith("sensor."):
            scan()

    scan()
    entry.async_on_unload(hass.bus.async_listen(er.EVENT_ENTITY_REGISTRY_UPDATED, registry_updated))


class PcEntity(Entity):
    """Entité d'un PC : rattachée à son appareil `mobile_app`, à jour de son capteur « Media »,
    et qui lui envoie des commandes par son action `notify.mobile_app_…`."""

    _attr_has_entity_name = True
    _attr_should_poll = False

    def __init__(self, pc: Pc, key: str) -> None:
        self.pc = pc
        device_id = pc.entry.data["device_id"]
        self._attr_unique_id = f"{device_id}_{key}"
        # L'appareil de `mobile_app` lui-même, pas un `DeviceInfo` : un `DeviceInfo` qui reprend ses
        # identifiants crée un second appareil, propre à pooka, au lieu de s'y greffer (vu sur HA 2026.12).
        self.device_entry = pc.device

    async def async_added_to_hass(self) -> None:
        self.follow(self.hass.states.get(self.pc.sensor))
        self.async_on_remove(async_track_state_change_event(self.hass, [self.pc.sensor], self._sensor_changed))

    @callback
    def _sensor_changed(self, event: Event) -> None:
        self.follow(event.data["new_state"])
        self.async_write_ha_state()

    @callback
    def follow(self, state: State | None) -> None:
        """Nouvel état du capteur « Media »."""
        self._attr_available = state is not None and state.state not in GONE

    async def command(self, message: str, data: dict[str, Any] | None = None) -> None:
        """Commande au PC : une notification `command_…`, comme pour l'appli Android."""
        payload: dict[str, Any] = {"message": message}
        if data is not None:
            payload["data"] = data
        service = f"mobile_app_{slugify(self.pc.entry.data['device_name'])}"
        await self.hass.services.async_call("notify", service, payload, blocking=True)
