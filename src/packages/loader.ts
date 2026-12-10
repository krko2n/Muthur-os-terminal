import * as fs from 'node:fs';
import * as path from 'node:path';
import { PackageManifest, validatePackageManifest } from './manifest';
import { KnownPermission, validatePermissions } from '../security/permissions';

export interface LoadedPackage {
  readonly dir: string;
  readonly ok: boolean;
  readonly manifest: PackageManifest | null;
  readonly permissions: KnownPermission[];
  readonly errors: string[];
  readonly warnings: string[];
  readonly fileCount: number;
}

function countFiles(dir: string): number {
  return fs.readdirSync(dir, { withFileTypes: true }).reduce(
    (n, entry) => n + (entry.isDirectory() ? countFiles(path.join(dir, entry.name)) : 1),
    0,
  );
}

/** Reads and validates a package folder: manifest, id/folder match, entrypoint, permissions. */
export function loadPackageDir(dir: string): LoadedPackage {
  const errors: string[] = [];
  const warnings: string[] = [];
  const manifestPath = path.join(dir, 'manifest.json');

  if (!fs.existsSync(dir) || !fs.statSync(dir).isDirectory()) {
    return { dir, ok: false, manifest: null, permissions: [], errors: [`Not a folder: ${dir}`], warnings, fileCount: 0 };
  }
  if (!fs.existsSync(manifestPath)) {
    return { dir, ok: false, manifest: null, permissions: [], errors: [`Missing manifest.json in ${dir}`], warnings, fileCount: countFiles(dir) };
  }

  let raw: unknown;
  try {
    raw = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
  } catch (error) {
    const reason = error instanceof Error ? error.message : String(error);
    return { dir, ok: false, manifest: null, permissions: [], errors: [`manifest.json is not valid JSON: ${reason}`], warnings, fileCount: countFiles(dir) };
  }

  const validation = validatePackageManifest(raw);
  const manifest = validation.ok ? validation.manifest : null;
  if (!validation.ok) errors.push(...validation.errors);

  if (manifest) {
    if (manifest.id !== path.basename(path.resolve(dir))) {
      warnings.push(`Folder name '${path.basename(path.resolve(dir))}' differs from package id '${manifest.id}'.`);
    }
    if (manifest.entrypoint && !fs.existsSync(path.join(dir, manifest.entrypoint))) {
      errors.push(`Entrypoint not found: ${manifest.entrypoint}`);
    }
  }

  let permissions: KnownPermission[] = [];
  const requested = (raw as Record<string, unknown> | null)?.permissions;
  if (requested !== undefined) {
    const result = validatePermissions(requested);
    if (result.ok) permissions = result.permissions;
    else {
      permissions = result.valid;
      errors.push(
        result.unknown.length
          ? `Unknown permissions: ${result.unknown.join(', ')}`
          : "Field 'permissions' must be an array of permission names.",
      );
    }
  }

  return { dir, ok: errors.length === 0, manifest, permissions, errors, warnings, fileCount: countFiles(dir) };
}
