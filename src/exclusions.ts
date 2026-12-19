const key="gm-offline-folders";
export const normalizeFolder=(value:string)=>value.trim().replace(/\\/g,"/").replace(/\/+$/,"").toLowerCase();
export function exclusions():string[]{
 try{
  const rules=JSON.parse(localStorage.getItem(key)??"null");
  if(Array.isArray(rules)&&rules.every(v=>typeof v==="string"))return rules
 }catch{}
 return ["Animados"];
}
export function saveExclusions(rules:string[]){localStorage.setItem(key,JSON.stringify(rules))}
export function excluded(path:string,rules:string[]){
 const dir=normalizeFolder(path);
 return rules.some(raw=>{
  const rule=normalizeFolder(raw);
  return rule&&(rule.includes("/")||rule.endsWith(":")?dir===rule||dir.startsWith(rule+"/"):dir.split("/").includes(rule))
 })
}
