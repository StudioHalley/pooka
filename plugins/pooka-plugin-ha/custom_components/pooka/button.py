"""Bouton « Lock » de chaque PC : verrouille la session Windows."""

from __future__ import annotations

from homeassistant.components.button import ButtonEntity
from homeassistant.config_entries import ConfigEntry
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .pc import Pc, PcEntity, track_pcs


async def async_setup_entry(hass: HomeAssistant, entry: ConfigEntry, add_entities: AddEntitiesCallback) -> None:
    track_pcs(hass, entry, lambda pc: add_entities([LockButton(pc)]))


class LockButton(PcEntity, ButtonEntity):
    # Nom d'entité : en anglais, comme les capteurs du PC (button.pooka_<pc>_lock).
    _attr_name = "Lock"
    _attr_icon = "mdi:monitor-lock"

    def __init__(self, pc: Pc) -> None:
        super().__init__(pc, "lock")

    async def async_press(self) -> None:
        await self.command("command_lock")
