type Options={title?:string;okLabel:string;cancelLabel:string};
export function confirm(message:string,options:Options):Promise<boolean>{
 return new Promise(resolve=>{
   const dialog=document.createElement("dialog");
   dialog.className="app-dialog";
   dialog.setAttribute("aria-labelledby","action-title");
   dialog.setAttribute("aria-describedby","action-text");
   const title=document.createElement("h2");
   title.id="action-title";title.textContent=options.title||options.okLabel;
   const body=document.createElement("p");
   body.id="action-text";body.textContent=message;
   const actions=document.createElement("footer");
   for(const yes of [false,true]){
     const button=document.createElement("button");
     button.type="button";
     button.autofocus=!yes;
     button.textContent=yes?options.okLabel:options.cancelLabel;
     button.className=yes?"btn "+(/Eliminar definitivamente/.test(options.okLabel)?"destructive":"btn-primary"):"btn";
     button.onclick=()=>dialog.close(yes?"yes":"no");
     actions.append(button);
   }
   dialog.append(title,body,actions);
   dialog.onclose=()=>{dialog.remove();resolve(dialog.returnValue==="yes")};
   document.body.append(dialog);dialog.showModal()
 })
}
