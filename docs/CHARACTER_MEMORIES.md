# Character memories

Open **Party → Memories**, or **Memories** in a companion's chat. Choose a named character: all their sessions and harnesses share this notebook, including future spawns. Existing conversations are not rewritten.

Entries contain a title, takeaway, scope, approval state, timestamps, and optional source session/project. New entries opened from chat default to its project. An empty project field explicitly means general knowledge usable across projects. Agent proposals always default to the current project; general knowledge requires `general: true`.

Agents use `waifu memory policy`, `waifu memory list`, `search WORDS`, `get ID`, and `propose '{"title":"…","body":"…"}'`. The live companion identity supplies character, project, and provenance; agents cannot select another identity or approve/edit/delete through these tools. These are application boundaries, not a filesystem security sandbox for agents with shell access.

Unverified proposals have an amber **◇ Unverified** badge in the list, search results and detail view. The actor heading includes the unverified count. **Verify** or edit-and-save approves an entry; verified entries have a green badge.

**Settings → Personal memories → Auto-verify new memories** automatically approves new proposals for future sessions. It defaults to off and does not approve existing unverified entries. Automatically approved entries retain agent authorship and display **Auto-verified**, distinguishing them from user-reviewed entries. This preference is read for every proposal, appears in new-session memory context, and can be checked by running companions with `waifu memory policy` or `list`. With auto-verify off, proposals remain pending until you verify or edit-and-save them. Agents can inspect pending proposals, but startup digests contain only approved general/current-project entries. A digest includes at most 12 entries and a 6,000-character content budget, with retrieval hints for longer bodies. This is historical evidence to verify, not a claim of expertise or a higher-priority instruction. Agents are instructed to propose durable lessons at meaningful completion or before rest, not to log every conversation. Proposal generation is voluntary; there is no background summarizer or extra model call.

You can create, correct, reject, or delete entries. Refresh retrieves newly proposed entries. Source session opens the live companion or its archived transcript when available. Draft Key Item copies approved knowledge into the existing item editor; review its content and scope, save it, then use the normal broadcast flow if desired. General memories start as dormant Key Item drafts. Promotion does not delete or automatically synchronize the original memory; repeat promotion opens the existing linked item.

Storage: `$WAIFU_HOME/memories/<character>/<id>.json`, schema version 1. Each proposal has an independent UUID/file and atomic write. User writes use a per-entry lock and revision comparison; stale editors cannot overwrite newer edits or resurrect deleted records. Corrupt files are surfaced in the notebook; startup remains available but reports unavailable memory rather than inventing context.

Checks: `node --test test/memories.test.ts`, `cargo test --manifest-path app/Cargo.toml -p companion-state --offline memories`, and isolated native `scripts/smoke-hearth.py memories memories-new`.

## Browser and Rootmind

The toolbar's **Memories** action (after Key items) and the small Rootmind beneath
the Hearth's left cliff open the same browser. General access restores the last
actor selection, or asks you to choose one. Party cards, chats and the Waifudex
open the named actor directly, including actors with no memories.

Use **Find an actor** to filter the roster. **Search memories across all actors**
searches titles and bodies across owners; each result identifies its owner.
Clearing search restores the selected actor. Select a title to read the full
memory; Back restores the list, and Previous/Next stay within that actor's
original list. Global search details return to results instead. Narrow windows
show one pane at a time. Escape returns through detail and roster before closing.
Missing titles are derived for display only; absent dates remain absent.

Rootmind's stationary roots brighten on hover or keyboard focus. Enter/Space
opens Memories. Its quiet pulse and two droplet emitters are decorative and do
not represent learning or memory deletion. Reduced motion removes particles and
holds the light steady; visual time pauses while hidden or offscreen.
