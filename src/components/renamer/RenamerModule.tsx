import {historyPage} from "../../history";
import {afterMovement} from "../Shelf";
import {associated,episodeFolder,groupFiles,video} from "../../library";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { BatchTools } from "./BatchTools";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {open} from "@tauri-apps/plugin-dialog";
import {confirm} from "../../confirm";
import {
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  Play,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Undo2,
} from "lucide-react";
import type {
  ApplyRenameResult,
  NumberingMode,
  PreviewStatus,
  RenameBatchRecord,
  RenameItemInput,
  RenamePreviewItem,
  RenamePreviewRequest,
  RenamePreviewResult,
  ScanResult,
  ScannedFile,
  TemplatePreset,
  TextCaseMode,
} from "../../types/media";

const AVAILABLE_TOKENS = [
  ["temp", "Temporada"], ["cap", "Capítulo"], ["nombre", "Nombre de la serie"],
  ["num", "Número de orden"], ["orig", "Nombre original"], ["ext", "Extensión"],
];

export function RenamerModule({active: visible, pageSize}: {active: boolean; pageSize: number}) {
  const [directory, setDirectory] = useState("");
  const [recursive, setRecursive] = useState(false);
  const [extensionsText, setExtensionsText] = useState(
    video.join(", "),
  );

  const [preserveExt,setPreserveExt]=useState(true);
  const [organize,setOrganize]=useState(false);
  const [sync,setSync]=useState(false);
  const [onlyConflicts,setOnlyConflicts]=useState(false);
  const [backwards,setBackwards]=useState(false);
  const [presets, setPresets] = useState<TemplatePreset[]>([]);
  const [pattern, setPattern] = useState("{temp}-{cap}-{nombre}.{ext}");
  const [defaultSeason, setDefaultSeason] = useState(1);
  const [defaultName, setDefaultName] = useState("");
  const [useBatchSeason, setUseBatchSeason] = useState(true);
  const [useBatchName, setUseBatchName] = useState(true);
  const [numberingMode, setNumberingMode] = useState<NumberingMode>(
    "detected_or_sequential",
  );
  const [startNumber, setStartNumber] = useState(1);
  const [caseMode, setCaseMode] = useState<TextCaseMode>("smart_title");
  const [prefix, setPrefix] = useState("");
  const [suffix, setSuffix] = useState("");
  const [findText, setFindText] = useState("");
  const [replaceText, setReplaceText] = useState("");

  const [scanResult, setScanResult] = useState<ScanResult | null>(null);
  const groups=useMemo(()=>groupFiles(scanResult?.files??[]),[scanResult]);
  const originals=useMemo(()=>new Map(groups.videos.map(f=>[f.id,f])),[groups]);
  const [items, setItems] = useState<RenameItemInput[]>([]);
  const [checked, setChecked] = useState<{request: RenamePreviewRequest; result: RenamePreviewResult} | null>(null);
  const [page, setPage] = useState(0);
  useEffect(() => setPage(0), [pageSize]);
  const scanId = useRef(0);
  const invalidateScan = () => {
    scanId.current++;
    setItems([]);
    setScanResult(null);
    setIsScanning(false);
    setChecked(null);
  };
  const [lastBatch,setLastBatch]=useState<RenameBatchRecord>();
  const [batchCount,setBatchCount]=useState(0);

  const [isScanning, setIsScanning] = useState(false);
  const [isApplying, setIsApplying] = useState(false);
  const [feedback, setFeedback] = useState<{
    type: "info" | "success" | "error";
    text: string;
  } | null>(null);

  const patternInputRef = useRef<HTMLInputElement | null>(null);

  const refreshHistory = useCallback(async () => {
    try {
      const [total,records]=await historyPage(0,1);
      setBatchCount(total);setLastBatch(records[0]);
    } catch (err) {
      setBatchCount(0);setLastBatch(undefined);
      setFeedback({type:'error',text:String(err)});
    }
  }, []);

  useEffect(() => {
    invoke<TemplatePreset[]>("get_template_presets")
      .then(setPresets)
      .catch(() => {});
    refreshHistory();
  }, [refreshHistory]);

  useEffect(()=>{
    const refresh=()=>{invalidateScan();void refreshHistory();};
    window.addEventListener("media-changed",refresh);
    return ()=>window.removeEventListener("media-changed",refresh);
  },[refreshHistory]);

  const toItemInputs = (files: ScannedFile[]): RenameItemInput[] =>
    files.map((f) => ({
      id: f.id,
      sourcePath: f.fullPath,
      signature: f.signature,
      seasonOverride: null,
      episodeOverride: null,
      nameOverride: null,
      detectedSeason: f.detected.season,
      detectedEpisode: f.detected.episode,
      detectedName: f.detected.name,
      enabled: true,
    }));

  const [requested,setRequested]=useState("");
  useEffect(()=>{
    const prepare=(e:Event)=>{
      if(isApplying)return;
      const dir=(e as CustomEvent<string>).detail;
      setDirectory(dir);setRecursive(false);setSync(true);setOrganize(true);setPreserveExt(true);
      setExtensionsText(video.join(", "));setRequested(dir);
    };
    window.addEventListener("organize-folder",prepare);
    return ()=>window.removeEventListener("organize-folder",prepare);
  },[isApplying]);
  const scanFolder = useCallback(
    async (targetDir: string, keepFeedback = false) => {
      if (!targetDir.trim()) return;
      const id = ++scanId.current;
      setIsScanning(true);
      setChecked(null);
      setItems([]);
      setScanResult(null);
      if (!keepFeedback) setFeedback(null);
      try {
        const extensions = extensionsText
          .split(",")
          .map((e) => e.trim())
          .filter(Boolean);

        const result = await invoke<ScanResult>("scan_media_folder", {
          options: {
            directory: targetDir.trim(),
            recursive,
            extensions:sync && extensions.length ? [...extensions,...associated] : extensions,
          },
        });

        if (id !== scanId.current) return;
        setPage(0);
        setScanResult(result);
        const primary=sync?groupFiles(result.files).videos:result.files;
        setItems(toItemInputs(primary));
        setOnlyConflicts(false);
        setBackwards(false);
        const mixedSeasons=new Set(primary.map(f=>f.detected.season)).size>1;
        const mixedNames=new Set(primary.map(f=>f.detected.name)).size>1;
        const folder=result.folderName.trim();
        const title=episodeFolder(result.directory,folder,primary);
        const common=!!title;
        if(!keepFeedback){
          setUseBatchSeason(!mixedSeasons);
          setUseBatchName(common||!mixedNames);
          setDefaultName(common?title:result.suggestedTitle||primary[0]?.detected.name||folder);
          if(mixedNames||mixedSeasons)setFeedback({type:"info",text:common?"Nombre común de la carpeta · "+title+". Se conserva la numeración detectada.":"Comprueba los nombres y temporadas individuales."});
        }
        setDefaultSeason(primary[0]?.detected.season ?? result.suggestedSeason ?? 1);
        if (primary.length === 0) {
          setFeedback({
            type: "info",
            text: "No se encontraron archivos con las extensiones seleccionadas en esta carpeta.",
          });
        }
      } catch (err) {
        if (id !== scanId.current) return;
        setFeedback({
          type: "error",
          text: String(err),
        });
      } finally {
        if (id === scanId.current) setIsScanning(false);
      }
    },
    [extensionsText, recursive,sync],
  );

  useEffect(() => {
    if(visible&&requested&&!isApplying){setRequested("");void scanFolder(requested)}
  },[requested,visible,isApplying,scanFolder]);
  useEffect(()=>{
    if (isApplying || !visible) return;
    let active = true;
    const listener = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (!active || payload.type !== "drop") return;
      if (payload.paths.length !== 1) {
        setFeedback({type: "info", text: "Arrastra una sola carpeta cada vez."});
        return;
      }
      setDirectory(payload.paths[0]);
      void scanFolder(payload.paths[0]);
    });
    return () => {
      active = false;
      void listener.then(stop => stop());
    };
  }, [isApplying, scanFolder, visible]);

  const handleBrowseFolder = async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "Selecciona la carpeta con tus videos o novelas",
      });
      if (typeof selected === "string" && selected.length > 0) {
        setDirectory(selected);
        await scanFolder(selected);
      }
    } catch (err) {
      setFeedback({
        type: "error",
        text: `No se pudo abrir el selector de carpetas: ${String(err)}`,
      });
    }
  };

  const previewRequest: RenamePreviewRequest | null = useMemo(() => {
    if (items.length === 0) return null;
    return {
      pattern,organize,preserveExt,
      defaultSeason: Number.isFinite(defaultSeason) ? defaultSeason : 1,
      defaultName,
      useBatchName,
      useBatchSeason,
      numberingMode,
      startNumber: Number.isFinite(startNumber) ? startNumber : 1,
      caseMode,
      findText,
      replaceText, prefix, suffix,
      items:sync?items.flatMap(item=>{
        const file=originals.get(item.id)!;
        return [item,...(groups.links.get(item.id)??[]).map(side=>({...item,id:side.id,signature:side.signature,
          sourcePath:side.fullPath,companionSuffix:side.fileName.slice(file.stem.length)}))];
      }):items,
    };
  }, [
    pattern,
    defaultSeason,
    defaultName,
    useBatchName,
    useBatchSeason,
    numberingMode,
    startNumber,
    caseMode,
    findText,
    replaceText, prefix, suffix,
    items, preserveExt, organize,sync,groups,originals,
  ]);

  const preview = checked && checked.request === previewRequest ? checked.result : null;
  useEffect(() => {
    if (!previewRequest) {
      setChecked(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
    invoke<RenamePreviewResult>("preview_rename", { request: previewRequest })
      .then((res) => {
        if (!cancelled) setChecked({ request: previewRequest, result: res });
      })
      .catch((err) => {
        if (!cancelled) {
          setFeedback({ type: "error", text: String(err) });
        }
      });
    }, 150);
    return () => {
      window.clearTimeout(timer);
      cancelled = true;
    };
  }, [previewRequest]);

  const handleApply = async () => {
    if (!previewRequest || !preview?.canApply) return;
    setIsApplying(true);
    setFeedback(null);
    try {
      const ext = (name: string) => name.includes(".") ? name.slice(name.lastIndexOf(".")).toLowerCase() : "";
      const changed = preview.items.filter(item => item.status === "ready" && ext(item.sourceName) !== ext(item.targetName)).length;
      const moveNotice=organize?"\nSe organizarán los archivos por temporada dentro de cada carpeta de origen.":"";
      const warning = changed ? `\n\nAtención: ${changed} archivos perderán su extensión o cambiarán de formato de nombre. El contenido no se convierte.` : "";
      if (!await confirm(`Vas a renombrar ${preview.readyCount} archivos en:\n${directory}${moveNotice}${warning}\n\n¿Continuar?`, {title:"Confirmar renombrado",okLabel:"Renombrar",cancelLabel:"Cancelar"})) return;
      setFeedback({type:"info",text:"Renombrando "+preview.readyCount+" archivos…"});
      const result = await invoke<ApplyRenameResult>("apply_rename", {
        request: previewRequest,
      });
      setBatchCount(n=>n+1);setLastBatch(result.batch);
      setFeedback({type:"info",text:"Actualizando las rutas de los archivos modificados…"});
      const syncNote=await afterMovement(result.batch.operations);
      setFeedback({
        type: "success",
        text: `¡Listo! Se renombraron ${result.renamedCount} archivos correctamente. Puedes revertirlo con "Deshacer último lote".`+syncNote,
      });
      if (organize && !recursive) {
        invalidateScan();
        setFeedback({type:"success",text:`Se organizaron ${result.renamedCount} archivos. Activa Subcarpetas para ver los destinos.`+syncNote});
      } else if (directory) {
        await scanFolder(directory, true);
      }
    } catch (err) {
      invalidateScan();
      await refreshHistory();
      setFeedback({ type: "error", text: String(err) });
    } finally {
      setIsApplying(false);
    }
  };

  const handleUndo = async () => {
    setIsApplying(true);
    setFeedback(null);
    try {
      const last = lastBatch;
      if (!last || !await confirm(`Se restaurarán ${last.operations.length} nombres. Primer archivo:\n${last.operations[0]?.toPath}\n\n¿Continuar?`, {title:"Deshacer último lote",okLabel:"Deshacer",cancelLabel:"Cancelar"})) return;
      setFeedback({type:"info",text:"Restaurando "+last.operations.length+" nombres…"});
      const count = await invoke<number>("undo_last_rename", {batchId: last.batchId});
      await refreshHistory();
      setFeedback({type:"info",text:"Actualizando las rutas de los archivos modificados…"});
      const syncNote=await afterMovement(last.operations,true);
      setFeedback({
        type: "success",
        text: `Se restauraron ${count} archivos a sus nombres anteriores.`+syncNote,
      });
      if (directory) {
        await scanFolder(directory, true);
      }
    } catch (err) {
      invalidateScan();
      await refreshHistory();
      setFeedback({ type: "error", text: String(err) });
    } finally {
      setIsApplying(false);
    }
  };

  const insertToken = (token: string) => {
    const input = patternInputRef.current;
    if (!input) {
      setPattern((prev) => prev + token);
      return;
    }
    const start = input.selectionStart ?? pattern.length;
    const end = input.selectionEnd ?? pattern.length;
    const next = pattern.slice(0, start) + token + pattern.slice(end);
    setPattern(next);
    requestAnimationFrame(() => {
      input.focus();
      const pos = start + token.length;
      input.setSelectionRange(pos, pos);
    });
  };

  const updateItem = (id: string, patch: Partial<RenameItemInput>) => {
    setItems((prev) =>
      prev.map((item) => (item.id === id ? { ...item, ...patch } : item)),
    );
  };

  const toggleAll = (enabled: boolean) => {
    setItems((prev) => prev.map((item) => ({ ...item, enabled })));
  };

  const previewMap = useMemo(() => {
    const map = new Map<string, RenamePreviewItem>();
    preview?.items.forEach((p) => map.set(p.id, p));
    return map;
  }, [preview]);

  const sides=(id:string)=>sync?groups.links.get(id)??[]:[];
  const conflict=(id:string)=>["collision","target_exists_on_disk","invalid_name","missing_source"].includes(previewMap.get(id)?.status??"");
  const shown=onlyConflicts ? items.filter(i=>conflict(i.id)||sides(i.id).some(s=>conflict(s.id))) : items;
  const currentPage=Math.max(0,Math.min(page,Math.ceil(shown.length/pageSize)-1));
  const allEnabled = items.length > 0 && items.every((i) => i.enabled);

  return (
    <div className="renamer-layout" inert={isApplying}>
      {isApplying && <div className="alert-banner alert-info" role="status">Operación en curso. Espera a que termine antes de cerrar.</div>}
      {/* Top Bar */}
      <div className="topbar">
        <div>
          <h1 className="page-title">Renombrador Masivo</h1>
          <p className="page-subtitle">
            Arrastra una carpeta aquí o selecciónala para empezar.
          </p>
        </div>

        <div className="topbar-actions">
          <button
            type="button"
            className="btn"
            disabled={!lastBatch?.operations[0]?.signature || isApplying || isScanning}
            onClick={handleUndo}
            title="Revertir el último lote renombrado"
          >
            <Undo2 size={16} />
            Deshacer lote {batchCount > 0 ? `(${batchCount})` : ""}
          </button>

          <button
            type="button"
            className="btn btn-success"
            disabled={!preview?.canApply || isApplying || isScanning}
            onClick={handleApply}
          >
            <Play size={16} />
            Aplicar renombrado ({preview?.readyCount ?? 0})
          </button>
        </div>
      </div>

      {feedback && (
        <div className={`alert-banner alert-${feedback.type}`}>
          <span>{feedback.text}</span>
          <button
            type="button"
            className="btn btn-ghost"
            style={{ height: 26, padding: "0 8px", fontSize: 12 }}
            onClick={() => setFeedback(null)}
          >
            Cerrar
          </button>
        </div>
      )}

      {/* Folder Picker Bar */}
      <section className="panel origin"><h2>Carpeta de origen</h2>
      <div className="folder-bar">
        <button
          type="button"
          className="btn btn-primary"
          onClick={handleBrowseFolder}
        >
          <FolderOpen size={16} />
          Elegir carpeta
        </button>

        <input
          type="text"
          className="folder-path-input"
          placeholder="Ruta de la carpeta (ej. D:\Novelas\Sol y Sombra)"
          value={directory}
          onChange={(e) => { invalidateScan(); setDirectory(e.target.value); }}
          onKeyDown={(e) => {
            if (e.key === "Enter") scanFolder(directory);
          }}
        />

        <div style={{ width: 210 }}>
          <input
            type="text"
            placeholder="Extensiones (vacío = todas)"
            value={extensionsText}
            onChange={(e) => { invalidateScan(); setExtensionsText(e.target.value); }}
            title="Extensiones separadas por coma"
          />
        </div>

        <label className="checkbox-inline">
          <input
            type="checkbox"
            checked={recursive}
            onChange={(e) => { invalidateScan(); setRecursive(e.target.checked); }}
          />
          Subcarpetas
        </label>

        <button
          type="button"
          className="btn"
          disabled={!directory.trim() || isScanning}
          onClick={() => scanFolder(directory)}
        >
          <RefreshCw size={15} className={isScanning ? "spin" : ""} />
          Escanear
        </button>
      </div>

      <div className="batch-options">
        <label className="checkbox-inline"><input type="checkbox" checked={preserveExt} onChange={e=>setPreserveExt(e.target.checked)}/>Añadir extensión si falta</label>
        <label className="checkbox-inline"><input type="checkbox" checked={sync} onChange={e=>{invalidateScan();setSync(e.target.checked);}}/>Vincular subtítulos y anexos</label>
        <label className="checkbox-inline"><input type="checkbox" checked={organize} onChange={e=>setOrganize(e.target.checked)}/>Organizar por temporada</label>
        <button type="button" className="btn" disabled={!items.length} onClick={()=>{setItems(old=>[...old].reverse());setBackwards(!backwards);setPage(0)}}>{backwards?"Restaurar orden":"Invertir orden"}</button>
        <label className="checkbox-inline"><input type="checkbox" checked={onlyConflicts} onChange={e=>{setOnlyConflicts(e.target.checked);setPage(0)}}/>Solo conflictos</label>
      </div>
      {organize && <small>Se creará una subcarpeta por temporada en cada carpeta de origen. Deshacer conserva las carpetas vacías.</small>}
      {sync && <small>Incluye subtítulos, imágenes y NFO con el mismo nombre base. Se conserva el idioma. {groups.unmatched.length} sin pareja se excluyen.</small>}
      </section>
      {!!scanResult?.warnings.length && <details className="panel"><summary>{scanResult.warnings.length} avisos de lectura</summary>{scanResult.warnings.map((w,i)=><p className="dup-path" key={i}>{w}</p>)}</details>}
      {/* Template & Parameters Panel */}
      <div className="panel">
        <h2>Reglas de nombre</h2>
        <div className="controls-grid">
          <div className="field col-4">
            <label>Preset rápido</label>
            <button type="button" className="btn quick-preset"
              aria-pressed={pattern === presets[0]?.pattern}
              onClick={() => setPattern(presets[0]?.pattern ?? "{temp}-{cap}-{nombre}.{ext}")}>
              <Sparkles size={16}/> Novela / Serie
            </button>
          </div>

          <div className="field col-5">
            <label>Plantilla de salida</label>
            <input
              ref={patternInputRef}
              type="text"
              className="mono-input"
              value={pattern}
              onChange={(e) => setPattern(e.target.value)}
              aria-label="Plantilla de salida" placeholder="{temp}-{cap}-{nombre}.{ext}"
            />
          </div>

          <div className="field col-3">
            <label>Formato de texto</label>
            <select
              value={caseMode}
              onChange={(e) => setCaseMode(e.target.value as TextCaseMode)}
            >
              <option value="smart_title">Título inteligente</option>
              <option value="original">Mantener original</option>
              <option value="upper">MAYÚSCULAS</option>
              <option value="lower">minúsculas</option>
            </select>
          </div>

          <div className="field col-2">
            <label>
              <span>Temporada</span>
              <label className="checkbox-inline" style={{ fontSize: 11 }}>
                <input
                  type="checkbox"
                  checked={useBatchSeason}
                  onChange={(e) => setUseBatchSeason(e.target.checked)}
                />
                Lote
              </label>
            </label>
            <input
              type="number"
              min={0}
              max={999}
              value={defaultSeason}
              onChange={(e) => setDefaultSeason(Number(e.target.value) || 0)}
            />
          </div>

          <div className="field col-4">
            <label>
              <span>Nombre de serie / novela</span>
              <label className="checkbox-inline" style={{ fontSize: 11 }}>
                <input
                  type="checkbox"
                  checked={useBatchName}
                  onChange={(e) => setUseBatchName(e.target.checked)}
                />
                Aplicar a todo el lote
              </label>
            </label>
            <input
              type="text"
              value={defaultName}
              onChange={(e) => {setDefaultName(e.target.value);setUseBatchName(true)}}
              aria-label="Nombre común de la carpeta" placeholder="Ej. Sol y Sombra"
            />
          </div>

          <div className="field col-3">
            <label>Numeración de capítulo</label>
            <select
              value={numberingMode}
              onChange={(e) =>
                setNumberingMode(e.target.value as NumberingMode)
              }
            >
              <option value="detected_or_sequential">
                Autodetectado (o secuencial)
              </option>
              <option value="sequential_only">
                Secuencial desde {startNumber}
              </option>
            </select>
          </div>

        </div>
        <details className="text-options">
          <summary>Ajustes de texto{(prefix||suffix||findText)?" · activos":""}</summary>
          <div className="text-fields">
          <div className="field col-3">
            <label>Buscar → Reemplazar (opcional)</label>
            <div style={{ display: "flex", gap: 6 }}>
              <input
                type="text"
                placeholder="Buscar"
                value={findText}
                onChange={(e) => setFindText(e.target.value)}
              />
              <input
                type="text"
                placeholder="Reemplazar"
                value={replaceText}
                onChange={(e) => setReplaceText(e.target.value)}
              />
            </div>
          </div>

          <input className="affix" aria-label="Prefijo" placeholder="Añadir prefijo" value={prefix} onChange={e => setPrefix(e.target.value)} />
          <input className="affix" aria-label="Sufijo" placeholder="Añadir sufijo" value={suffix} onChange={e => setSuffix(e.target.value)} />

          </div>
        </details>
        <div className="tokens-row">
          <div className="token-group" role="group" aria-label="Insertar parámetro">
            {AVAILABLE_TOKENS.map(([key, label]) => (
              <button key={key} type="button" className="token-pill"
                title={label} aria-label={`Insertar ${key}`}
                onMouseDown={e => e.preventDefault()}
                onClick={() => insertToken(`{${key}}`)}>{key}</button>
            ))}
          </div>
          {numberingMode === "sequential_only" && (
            <div
              style={{
                marginLeft: "auto",
                display: "flex",
                alignItems: "center",
                gap: 6,
                fontSize: 12,
                color: "var(--text-secondary)",
              }}
            >
              <span>Iniciar en:</span>
              <input
                type="number"
                className="inline-num"
                min={0}
                value={startNumber}
                onChange={(e) => setStartNumber(Number(e.target.value) || 1)}
              />
            </div>
          )}
        </div>
      </div>

      <details className="panel pattern-editor">
        <summary>Editar parámetros y separadores</summary>
        <div className="batch-options">
          {(["temp","cap","num"] as const).map(k=>{
            const token=new RegExp("\\{"+k+"(?::(\\d+))?\\}","gi");
            const match=new RegExp(token.source,"i").exec(pattern);
            return <label key={k}>{k} · dígitos
              <select disabled={!match} value={Number(match?.[1]??2)}
                onChange={e=>setPattern(pattern.replace(token,"{"+k+(e.target.value==="2"?"":":"+e.target.value)+"}"))}>
                {[1,2,3,4,5,6,7,8,9,10].map(n=><option key={n} value={n}>{String(1).padStart(n,"0")}</option>)}
              </select>
            </label>
          })}
          {[" - ","_","."].map(v=><button type="button" className="btn" key={v} onClick={()=>insertToken(v)}>Insertar {v}</button>)}
          <button type="button" className="btn" onClick={()=>setPattern("")}>Vaciar plantilla</button>
        </div>
      </details>
      <BatchTools
        rules={{pattern, prefix, suffix, findText, replaceText, caseMode, numberingMode, startNumber, useBatchName, useBatchSeason}}
        apply={r => {
          setPattern(r.pattern);
          setPrefix(r.prefix);
          setSuffix(r.suffix);
          setFindText(r.findText);
          setReplaceText(r.replaceText);
          setCaseMode(r.caseMode);
          setNumberingMode(r.numberingMode);
          setStartNumber(r.startNumber);
          setUseBatchName(r.useBatchName);
          setUseBatchSeason(r.useBatchSeason && new Set(items.map(i=>i.detectedSeason)).size<=1);
          setFeedback({type:"info", text:"Perfil cargado. Revisa la vista previa antes de aplicar."});
        }}
      />

      {/* Preview Table */}
      <div className="panel preview-panel">
        <div className="preview-header">
          <div style={{ fontSize: 13.5, fontWeight: 600 }}>
            Vista previa{" "}
            {scanResult ? `· ${scanResult.files.length} archivos` : ""}
          </div>

          {preview && (
            <div className="stats-pills">
              <span className="stat-pill stat-ready">
                <CheckCircle2 size={13} /> {preview.readyCount} listos
              </span>
              <span className="stat-pill stat-unchanged">
                {preview.unchangedCount} sin cambios
              </span>
              {preview.conflictCount > 0 && (
                <span className="stat-pill stat-conflict">
                  <AlertTriangle size={13} /> {preview.conflictCount} conflictos
                </span>
              )}
            </div>
          )}
        </div>

        {shown.length > pageSize && <div className="page-nav">
          <button className="btn" disabled={!currentPage} onClick={() => setPage(currentPage - 1)}>Anterior</button>
          <span>{currentPage * pageSize + 1}–{Math.min(shown.length, (currentPage + 1) * pageSize)} de {shown.length} · La selección y los cambios se aplican al lote completo</span>
          <button className="btn" disabled={(currentPage+1)*pageSize >= shown.length} onClick={() => setPage(currentPage + 1)}>Siguiente</button>
        </div>}
        {onlyConflicts && <small>El filtro solo cambia la vista. La selección y el botón Aplicar afectan a todo el lote.</small>}
        <div className="table-scroll" key={currentPage}>
          {isScanning ? <div className="empty-state" role="status">Leyendo la carpeta…</div> : onlyConflicts && !shown.length ? <div className="empty-state">Sin conflictos visibles</div> : items.length === 0 ? (
            <div className="empty-state">
              <div className="empty-icon">
                <Sparkles size={26} />
              </div>
              <div style={{ fontSize: 16, fontWeight: 600, color: "var(--text-primary)" }}>
                Selecciona una carpeta para empezar
              </div>
              <div style={{ maxWidth: 460, fontSize: 13.5, lineHeight: 1.55 }}>
                Por ejemplo, abre una carpeta con archivos como{" "}
                <code>sol y sombra 1.mpg</code>, <code>sol y sombra 2.mpg</code>{" "}
                y mira al instante cómo quedarán como{" "}
                <code>01-01-Sol y Sombra.mpg</code> antes de tocar ningún archivo.
              </div>
              <button
                type="button"
                className="btn btn-primary"
                onClick={handleBrowseFolder}
              >
                <FolderOpen size={16} />
                Elegir carpeta ahora
              </button>
            </div>
          ) : (
            <table className="preview-table">
              <thead>
                <tr>
                  <th style={{ width: 38 }}>
                    <input
                      type="checkbox"
                      aria-label="Seleccionar todo el lote" disabled={onlyConflicts}
                      checked={allEnabled}
                      onChange={(e) => toggleAll(e.target.checked)}
                    />
                  </th>
                  <th>Archivo original</th>
                  <th style={{ width: 82 }}>Temp</th>
                  <th style={{ width: 82 }}>Cap</th>
                  <th style={{ width: 175 }}>Nombre</th>
                  <th>Nuevo nombre</th>
                  <th style={{ width: 140 }}>Estado</th>
                </tr>
              </thead>
              <tbody>
                {shown.slice(currentPage * pageSize, (currentPage + 1) * pageSize).map((item) => {
                  const row = previewMap.get(item.id);
                  const hasOverride =
                    item.seasonOverride !== null ||
                    item.episodeOverride !== null ||
                    item.nameOverride !== null;

                  return (
                    <tr
                      key={item.id}
                      className={!item.enabled ? "row-disabled" : ""}
                    >
                      <td>
                        <input
                          type="checkbox"
                          checked={item.enabled}
                          onChange={(e) =>
                            updateItem(item.id, { enabled: e.target.checked })
                          }
                        />
                      </td>
                      <td>
                        <div className="file-orig">
                          {row?.sourceName ?? item.sourcePath}
                          {sides(item.id).map(side=><div key={side.id} className="attached">+ {side.fileName}</div>)}
                        </div>
                      </td>
                      <td>
                        <input
                          type="number"
                          className="inline-num"
                          min={0}
                          value={
                            item.seasonOverride ?? row?.effectiveSeason ?? 1
                          }
                          onChange={(e) =>
                            updateItem(item.id, {
                              seasonOverride:
                                e.target.value === ""
                                  ? null
                                  : Number(e.target.value),
                            })
                          }
                        />
                      </td>
                      <td>
                        <input
                          type="number"
                          className="inline-num"
                          min={0}
                          value={
                            item.episodeOverride ?? row?.effectiveEpisode ?? 1
                          }
                          onChange={(e) =>
                            updateItem(item.id, {
                              episodeOverride:
                                e.target.value === ""
                                  ? null
                                  : Number(e.target.value),
                            })
                          }
                        />
                      </td>
                      <td>
                        <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                          <input
                            type="text"
                            className="inline-text"
                            value={
                              item.nameOverride ?? row?.effectiveName ?? ""
                            }
                            onChange={(e) =>
                              updateItem(item.id, {
                                nameOverride: e.target.value,
                              })
                            }
                          />
                          {hasOverride && (
                            <button
                              type="button"
                              className="btn btn-ghost"
                              title="Restablecer edición manual de esta fila"
                              style={{ height: 28, width: 28, padding: 0 }}
                              onClick={() =>
                                updateItem(item.id, {
                                  seasonOverride: null,
                                  episodeOverride: null,
                                  nameOverride: null,
                                })
                              }
                            >
                              <RotateCcw size={13} />
                            </button>
                          )}
                        </div>
                      </td>
                      <td>
                        <div
                          className={`file-target ${
                            row &&
                            ["collision", "target_exists_on_disk", "invalid_name", "missing_source"].includes(
                              row.status,
                            )
                              ? "conflict"
                              : ""
                          }`}
                        >
                          {organize ? row?.targetPath ?? "—" : row?.targetName ?? "—"}
                        </div>
                        {sides(item.id).map(side=><div key={side.id} className={conflict(side.id)?"attached issue":"attached"}>{previewMap.get(side.id)?.targetName} {previewMap.get(side.id)?.message}</div>)}
                        {row?.message && (
                          <div
                            style={{
                              fontSize: 11,
                              color:
                                row.status === "unchanged"
                                  ? "var(--text-muted)"
                                  : "#fca5a5",
                              marginTop: 2,
                            }}
                          >
                            {row.message}
                          </div>
                        )}
                      </td>
                      <td>{renderStatusBadge(row?.status)}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}

function renderStatusBadge(status?: PreviewStatus) {
  switch (status) {
    case "ready":
      return <span className="status-badge status-ready">Listo</span>;
    case "unchanged":
      return <span className="status-badge status-unchanged">Sin cambios</span>;
    case "disabled":
      return <span className="status-badge status-disabled">Omitido</span>;
    case "collision":
      return <span className="status-badge status-error">Colisión</span>;
    case "target_exists_on_disk":
      return <span className="status-badge status-error">Ya existe</span>;
    case "invalid_name":
      return <span className="status-badge status-error">Inválido</span>;
    case "missing_source":
      return <span className="status-badge status-error">No encontrado</span>;
    default:
      return null;
  }
}
