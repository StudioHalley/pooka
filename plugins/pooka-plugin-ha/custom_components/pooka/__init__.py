"""pooka : les PC où tourne l'avatar pooka, pilotés depuis Home Assistant.

pooka s'enregistre comme une appli compagnon (intégration `mobile_app`). Avec le réglage
« Contrôle du PC » (`remote_control`) du plugin pooka-plugin-ha, il publie le capteur
`sensor.pooka_<pc>_media` et obéit aux commandes reçues comme des notifications
(`command_media`, `command_volume_level`…). `mobile_app` ne sait créer que des capteurs : cette
intégration ajoute à chaque PC un `media_player` et un bouton « Lock », rattachés au même
appareil, qui lisent ce capteur et envoient ces commandes.
"""

from __future__ import annotations

from homeassistant.config_entries import ConfigEntry
from homeassistant.const import Platform
from homeassistant.core import HomeAssistant

PLATFORMS = [Platform.BUTTON, Platform.MEDIA_PLAYER]


async def async_setup_entry(hass: HomeAssistant, entry: ConfigEntry) -> bool:
    await hass.config_entries.async_forward_entry_setups(entry, PLATFORMS)
    return True


async def async_unload_entry(hass: HomeAssistant, entry: ConfigEntry) -> bool:
    return await hass.config_entries.async_unload_platforms(entry, PLATFORMS)
