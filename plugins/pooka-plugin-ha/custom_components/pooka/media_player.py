"""Lecteur média de chaque PC (`media_player.pooka_<pc>`).

- État : celui du média en cours de Windows (`playing`, `paused`, `idle`), `off` quand l'écran
  est éteint et que rien ne joue ; indisponible quand pooka est arrêté.
- Allumer / éteindre : l'écran. ⏯ ⏭ ⏮ ⏹ : le média en cours. Volume et sourdine : la sortie
  audio par défaut du PC.
"""

from __future__ import annotations

from homeassistant.components.media_player import (
    MediaPlayerEntity,
    MediaPlayerEntityFeature as Feature,
    MediaPlayerState,
    MediaType,
)
from homeassistant.config_entries import ConfigEntry
from homeassistant.core import HomeAssistant, State, callback
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from .pc import Pc, PcEntity, track_pcs

STATES = {"playing": MediaPlayerState.PLAYING, "paused": MediaPlayerState.PAUSED}


async def async_setup_entry(hass: HomeAssistant, entry: ConfigEntry, add_entities: AddEntitiesCallback) -> None:
    track_pcs(hass, entry, lambda pc: add_entities([PcMediaPlayer(pc)]))


class PcMediaPlayer(PcEntity, MediaPlayerEntity):
    # Le nom de l'appareil : media_player.pooka_<pc>.
    _attr_name = None
    _attr_supported_features = (
        Feature.PLAY
        | Feature.PAUSE
        | Feature.STOP
        | Feature.NEXT_TRACK
        | Feature.PREVIOUS_TRACK
        | Feature.VOLUME_SET
        | Feature.VOLUME_MUTE
        | Feature.VOLUME_STEP
        | Feature.TURN_ON
        | Feature.TURN_OFF
    )
    _attr_volume_step = 0.05

    def __init__(self, pc: Pc) -> None:
        super().__init__(pc, "media_player")

    @callback
    def follow(self, state: State | None) -> None:
        super().follow(state)
        a = state.attributes if state is not None else {}
        status = state.state if state is not None else None
        screen_off = a.get("screen") == "off"
        if screen_off and status != "playing":
            self._attr_state = MediaPlayerState.OFF
        else:
            self._attr_state = STATES.get(status, MediaPlayerState.IDLE)
        self._attr_media_title = a.get("media_title")
        self._attr_media_artist = a.get("media_artist")
        self._attr_media_album_name = a.get("media_album_name")
        self._attr_media_content_type = MediaType.MUSIC if self._attr_media_title else None
        self._attr_app_name = a.get("app_name")
        self._attr_volume_level = a.get("volume_level")
        self._attr_is_volume_muted = a.get("is_volume_muted")
        self._attr_extra_state_attributes = {"screen": a.get("screen")}

    async def _media(self, command: str) -> None:
        await self.command("command_media", {"media_command": command})

    async def async_media_play(self) -> None:
        await self._media("play")

    async def async_media_pause(self) -> None:
        await self._media("pause")

    async def async_media_play_pause(self) -> None:
        await self._media("play_pause")

    async def async_media_stop(self) -> None:
        await self._media("stop")

    async def async_media_next_track(self) -> None:
        await self._media("next")

    async def async_media_previous_track(self) -> None:
        await self._media("previous")

    async def async_set_volume_level(self, volume: float) -> None:
        await self.command("command_volume_level", {"command": round(volume * 100)})
        # Montré tout de suite ; le capteur confirme dans la seconde.
        self._attr_volume_level = volume
        self.async_write_ha_state()

    async def async_mute_volume(self, mute: bool) -> None:
        await self.command("command_volume_mute", {"command": mute})
        self._attr_is_volume_muted = mute
        self.async_write_ha_state()

    async def async_turn_on(self) -> None:
        await self.command("command_screen_on")

    async def async_turn_off(self) -> None:
        await self.command("command_screen_off")
