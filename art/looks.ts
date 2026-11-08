// Optional procedural portrait template for future characters. The current roster uses imported art.

export type HairStyle = "twintails" | "hime" | "bob";

export interface Look {
  style: HairStyle;
  /** Clothing detail: sailor collar + ribbon, cardigan buttons, hoodie strings. */
  outfit: "sailor" | "cardigan" | "hoodie";
  /** Blush on the idle face too. */
  rosy?: boolean;
  /** Eyebrow set used for idle/working (other states override). */
  brows: "soft" | "fierce";
  /** Mouth used for idle (other states are shared). */
  idleMouth: "smile" | "pout" | "flat";
  colors: Record<string, string>;
}

export const BASE: Record<string, string> = {
  outline: "#2a1b26",
  skin: "#f7d7c0",
  skinShadow: "#e3aa92",
  eyeWhite: "#ffffff",
  mouth: "#7a2f3a",
  tongue: "#e0707a",
  blush: "#f39aa3",
  sweat: "#8fd3ff",
  sparkle: "#ffe26a",
  tear: "#8fd3ff",
  collar: "#f1efe8",
};

export const LOOKS: Record<string, Look> = {
  example: {
    style: "twintails",
    outfit: "sailor",
    brows: "fierce",
    idleMouth: "pout",
    colors: {
      hair: "#d23b33",
      hairShadow: "#94221f",
      hairHi: "#ff8066",
      iris: "#e0891e",
      irisDark: "#7f420a",
      cloth: "#2e3a66",
      clothShadow: "#1f274a",
      accent: "#3a2a4a",
      ribbon: "#e0483e",
    },
  },
};
