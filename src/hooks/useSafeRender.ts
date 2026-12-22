import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

let known: Promise<boolean> | null = null;

/** True when MUTHUR draws without a GPU (virtual machines, broken drivers). */
export function useSafeRender(): boolean {
  const [safe, setSafe] = useState(false);
  useEffect(() => {
    known ??= invoke<{ safeRender: boolean }>('get_render_profile').then((profile) => profile.safeRender, () => false);
    void known.then(setSafe);
  }, []);
  return safe;
}
