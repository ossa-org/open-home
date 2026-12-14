import {
  Bath,
  BedDouble,
  Blinds,
  CookingPot,
  DoorOpen,
  Fan,
  House,
  Lightbulb,
  LightbulbOff,
  Moon,
  Music,
  Pause,
  Play,
  Power,
  Sofa,
  Sparkles,
  Square,
  Sun,
  Trees,
  Tv,
  Zap,
  type LucideIcon,
} from "lucide-react";
import type { ActionMeaning, Meaning } from "../things/words";

/** The icons a button can have, by the name that is kept. */
export const ICONS: Record<string, LucideIcon> = {
  power: Power,
  play: Play,
  pause: Pause,
  stop: Square,
  house: House,
  light: Lightbulb,
  dark: LightbulbOff,
  sun: Sun,
  moon: Moon,
  sparkles: Sparkles,
  bed: BedDouble,
  bath: Bath,
  kitchen: CookingPot,
  sofa: Sofa,
  door: DoorOpen,
  blinds: Blinds,
  fan: Fan,
  tv: Tv,
  music: Music,
  garden: Trees,
  zap: Zap,
};

const MEANT: Partial<Record<Meaning | ActionMeaning, string>> = { start: "play", pause: "pause", stop: "stop", home: "house", "on-off": "power" };

export const iconFor = (means?: Meaning | ActionMeaning) => (means && MEANT[means]) ?? "zap";
