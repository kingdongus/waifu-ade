// Proposal: adapters around existing app domain data; no new business-state storage.
export type EntityRef = { kind:'agent'|'terminal'|'quest'|'workspace'; id:string };
export type WorldUiAction =
  | { type:'hover'; target:EntityRef|null }
  | { type:'select'; target:EntityRef|null }
  | { type:'locate'; target:EntityRef } // from explicit user gesture only
  | { type:'open-terminal'; terminalId:string }
  | { type:'open-quest'; questId:string };

export type AgentSignal = {
  id:string; terminalId:string; episodeId?:string; createdAt:number;
  kind:'needs_input'|'approval'|'message'|'error'|'report';
  actionable:boolean; acknowledgedAt?:number; title:string;
};

export function isAttention(signal:AgentSignal): boolean {
  return !signal.acknowledgedAt && signal.actionable &&
    (signal.kind==='needs_input' || signal.kind==='approval');
}

// Routing should invoke existing terminal, approval, quest, and camera services.
// Never infer a successful work outcome or grant approval from visual state alone.
