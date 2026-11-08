// Built-in command shortcuts. Custom commands still pass through unchanged.
// References: code.claude.com/docs/en/interactive-mode
// and developers.openai.com/codex/cli/slash-commands.
const common = {
  compact: 'Summarize context', model: 'Choose a model', status: 'Session information',
  mcp: 'MCP connections', permissions: 'Permission settings', plan: 'Plan mode',
  resume: 'Resume a session', rename: 'Rename this session', diff: 'Review changes',
};
const catalogs = {
  claude: {...common, help:'Available commands', usage:'Usage limits', cost:'Token costs',
    context:'Context usage', clear:'Clear this conversation', config:'Settings',
    memory:'Edit memory', agents:'Manage agents', skills:'Available skills',
    hooks:'Manage hooks', doctor:'Check installation', export:'Export conversation',
    rewind:'Rewind conversation', fast:'Fast mode', vim:'Vim input mode'},
  codex: {...common, new:'New conversation', review:'Review code', init:'Create AGENTS.md',
    fork:'Fork this conversation', mention:'Attach a file', feedback:'Send feedback',
    experimental:'Experimental features', statusline:'Configure status line',
    theme:'Choose a theme', goal:'Manage a task goal', fast:'Fast mode'},
};
export function slashMatches(agent, draft) {
  if (!/^\/[a-z-]*$/i.test(draft)) return [];
  return Object.entries(catalogs[agent] || {}).sort(([a],[b]) => a.localeCompare(b))
    .map(([name,description]) => ({command:`/${name}`,description}))
    .filter(item => item.command.startsWith(draft.toLowerCase()));
}
