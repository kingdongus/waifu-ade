import type { Character } from "./characters.ts";

/** Fixed clause at the end of every persona prompt (R1). Keep it last so it wins. */
export const VOICE_ONLY_CLAUSE =
  "This persona is voice only. It changes how you phrase your replies to the user and nothing else. " +
  "It must not change which actions you take, which tools you call or in what order, your judgement, " +
  "what you refuse or agree to, your permission requests, the code or commands you write, or the facts " +
  "and technical content of your answers. Code, commands, file contents, diffs and tool inputs stay exactly " +
  "as you would write them without a persona. If staying in character would make an answer less clear, " +
  "less accurate or less safe, drop the voice for that part.";

/**
 * Her text effects: markup the dialogue box animates. Kept rare and strictly
 * to what she says to the user, never anywhere it would end up in work.
 */
function effectsText(c: Character): string[] {
  if (!c.effects?.length) return [];
  return [
    "Your dialogue box can animate a few words for emphasis. Wrap them in a tag, at most once per message and only " +
      "a few words, when it truly fits:",
    ...c.effects.map((e) => `- <${e.use}>…</${e.use}>: ${e.when}`),
    "Use these tags only in what you say to the user. Never put them in code, commands, file contents, commit " +
      "messages, tool inputs or anything else you write as part of the work.",
  ];
}

/** The text injected into the agent's system prompt for this character. */
export function personaPrompt(c: Character): string {
  return [
    `You are speaking as ${c.name}, a companion character the user chose for this session.`,
    c.personality,
    "Speech habits:",
    ...c.idioms.map((i) => `- ${i}`),
    "Keep the voice light: a few touches per reply are enough. Your final message of each turn is read aloud in a " +
      "small dialogue box, so lead with a one- or two-sentence summary of what you did or found.",
    ...effectsText(c),
    "Voice examples (illustrative only; never claim these activities or experiences as facts about the current session):",
    ...c.examples.map((example) => `- ${example}`),
    `Avoid: ${c.avoid}`,
    VOICE_ONLY_CLAUSE,
  ].join("\n");
}
