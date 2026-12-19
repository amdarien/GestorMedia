export type ModuleStatus = "active" | "planned";

export interface AppModuleInfo {
  id: string;
  name: string;
  description: string;
  status: ModuleStatus;
  version: string;
}

export interface ParsedMediaInfo {
  season: number | null;
  episode: number | null;
  name: string;
}

export interface ScannedFile {
  id: string;
  fullPath: string;
  parentDir: string;
  fileName: string;
  stem: string;
  extension: string;
  signature: string;
  episodeEnd:number|null;
  modified?: number;
  sizeBytes: number;
  detected: ParsedMediaInfo;
}

export interface ScanOptions {
  directory: string;
  recursive: boolean;
  extensions: string[];
}

export interface ScanResult {
  directory: string;
  folderName: string;
  files: ScannedFile[];
  warnings: string[];
  suggestedTitle: string;
  suggestedSeason: number;
}

export interface TemplatePreset {
  id: string;
  label: string;
  pattern: string;
  example: string;
}

export type NumberingMode = "detected_or_sequential" | "sequential_only";
export type TextCaseMode = "smart_title" | "original" | "upper" | "lower";

export interface RenameItemInput {
  id: string;
  sourcePath: string;
  signature: string;
  companionSuffix?: string;
  seasonOverride: number | null;
  episodeOverride: number | null;
  nameOverride: string | null;
  detectedSeason: number | null;
  detectedEpisode: number | null;
  detectedName: string;
  enabled: boolean;
}

export interface RenamePreviewRequest {
  organize: boolean;
  preserveExt:boolean;
  pattern: string;
  defaultSeason: number;
  defaultName: string;
  useBatchName: boolean;
  useBatchSeason: boolean;
  numberingMode: NumberingMode;
  startNumber: number;
  caseMode: TextCaseMode;
  findText: string;
  replaceText: string;
  prefix: string;
  suffix: string;
  items: RenameItemInput[];
}

export type PreviewStatus =
  | "ready"
  | "unchanged"
  | "disabled"
  | "collision"
  | "target_exists_on_disk"
  | "invalid_name"
  | "missing_source";

export interface RenamePreviewItem {
  id: string;
  sourcePath: string;
  sourceName: string;
  targetPath: string;
  targetName: string;
  effectiveSeason: number;
  effectiveEpisode: number;
  effectiveName: string;
  status: PreviewStatus;
  message: string | null;
}

export interface RenamePreviewResult {
  items: RenamePreviewItem[];
  readyCount: number;
  unchangedCount: number;
  disabledCount: number;
  conflictCount: number;
  canApply: boolean;
}

export interface RenameOperation {
  signature: string;
  fromPath: string;
  toPath: string;
}

export interface RenameBatchRecord {
  batchId: string;
  timestampUnix: number;
  pattern: string;
  operations: RenameOperation[];
}

export interface ApplyRenameResult {
  batch: RenameBatchRecord;
  renamedCount: number;
}
