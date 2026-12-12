# OpenRose

The language for controlling ROSE / ROSESELSA headphones: what a model offers, what the user can change, and what the device says back.

## Language

**Capability**:
A user-facing control that a model's RoseLink configuration exposes, such as spatial audio or tap control. Having it means the configuration builds the control. It does not prove that the firmware accepts writes to it.
_Avoid_: feature, function

**Setting**:
One value the user can write and the device reports back. It belongs to exactly one **Capability**, and a **Capability** may group several of them, such as spatial audio's switch, head tracking and content.
_Avoid_: option, field, property

**Reported value**:
The last value the device reported for a **Setting**, or for read-only state such as battery or firmware. A write never sets it.
_Avoid_: current value, state
