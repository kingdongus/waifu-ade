// Waifu's folders (src/paths.ts): its own home for the helpers, seen marks, shared instructions and pasted
// images, and the state folder for chat logs and spawn records. Not Herdr's folder: that holds only this mod
// (and, through a link `waifu install` makes, the pasted images the previews are shown from).
import { home } from "herdr";

export const waifuHome = () => `${home()}/.config/waifu`;
export const helper = (name) => `${waifuHome()}/helpers/${name}`;
export const defaultStateDir = () => `${home()}/.local/state/waifu`;
