// One SVG icon family (Lucide's geometry, 24x24, 2px stroke), drawn as template images and tinted by `Icon`.
import bluetooth from "../../assets/icons/bluetooth.svg";
import bluetooth_connected from "../../assets/icons/bluetooth-connected.svg";
import headphones from "../../assets/icons/headphones.svg";
import chevron_right from "../../assets/icons/chevron-right.svg";
import chevron_left from "../../assets/icons/chevron-left.svg";
import chevron_down from "../../assets/icons/chevron-down.svg";
import check from "../../assets/icons/check.svg";
import x from "../../assets/icons/x.svg";
import refresh from "../../assets/icons/refresh.svg";
import battery from "../../assets/icons/battery.svg";
import battery_charging from "../../assets/icons/battery-charging.svg";
import sliders from "../../assets/icons/sliders.svg";
import activity from "../../assets/icons/activity.svg";
import search from "../../assets/icons/search.svg";
import volume from "../../assets/icons/volume.svg";
import ear from "../../assets/icons/ear.svg";
import hand from "../../assets/icons/hand.svg";
import flask from "../../assets/icons/flask.svg";
import gamepad from "../../assets/icons/gamepad.svg";
import equalizer from "../../assets/icons/equalizer.svg";
import link from "../../assets/icons/link.svg";
import alert from "../../assets/icons/alert.svg";
import info from "../../assets/icons/info.svg";
import spinner from "../../assets/icons/spinner.svg";
import languages from "../../assets/icons/languages.svg";
import ellipsis from "../../assets/icons/ellipsis.svg";
import unplug from "../../assets/icons/unplug.svg";
import bell from "../../assets/icons/bell.svg";
import copy from "../../assets/icons/copy.svg";
import clock from "../../assets/icons/clock.svg";
import circle_check from "../../assets/icons/circle-check.svg";
import circle_x from "../../assets/icons/circle-x.svg";
import arrow_left from "../../assets/icons/arrow-left.svg";
import signal from "../../assets/icons/signal.svg";
import layout from "../../assets/icons/layout.svg";
import plus from "../../assets/icons/plus.svg";
import external_link from "../../assets/icons/external-link.svg";
import contrast from "../../assets/icons/contrast.svg";
import panel_bottom from "../../assets/icons/panel-bottom.svg";
import blend from "../../assets/icons/blend.svg";

/** Every icon of the app by name. */
export const icons = {
  "bluetooth": bluetooth,
  "bluetooth-connected": bluetooth_connected,
  "headphones": headphones,
  "chevron-right": chevron_right,
  "chevron-left": chevron_left,
  "chevron-down": chevron_down,
  "check": check,
  "x": x,
  "refresh": refresh,
  "battery": battery,
  "battery-charging": battery_charging,
  "sliders": sliders,
  "activity": activity,
  "search": search,
  "volume": volume,
  "ear": ear,
  "hand": hand,
  "flask": flask,
  "gamepad": gamepad,
  "equalizer": equalizer,
  "link": link,
  "alert": alert,
  "info": info,
  "spinner": spinner,
  "languages": languages,
  "ellipsis": ellipsis,
  "unplug": unplug,
  "bell": bell,
  "copy": copy,
  "clock": clock,
  "circle-check": circle_check,
  "circle-x": circle_x,
  "arrow-left": arrow_left,
  "signal": signal,
  "layout": layout,
  "plus": plus,
  "external-link": external_link,
  "contrast": contrast,
  "panel-bottom": panel_bottom,
  "blend": blend,
} as const;

/** The name of an icon of the family. */
export type IconName = keyof typeof icons;
