import {invoke} from "@tauri-apps/api/core";
import type {RenameBatchRecord} from "./types/media";

// Home and the renamer can mount together. Opening the journal takes an
// exclusive lock for crash recovery, so serialize their short read requests.
let pending = Promise.resolve();
export function historyPage(offset:number,limit:number){
  const next=pending.then(()=>invoke<[number,RenameBatchRecord[]]>("get_undo_history",{offset,limit}));
  pending=next.then(()=>{},()=>{});
  return next;
}
