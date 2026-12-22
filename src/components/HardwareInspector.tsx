import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';

interface HardwareInfo {
  manufacturer: string;
  model: string;
  chassis: string;
}

export default function HardwareInspector() {
  const [info, setInfo] = useState<HardwareInfo | null>(null);

  useEffect(() => {
    const fetch = async () => {
      try {
        const data = await invoke('get_hardware_info') as HardwareInfo;
        setInfo(data);
      } catch {}
    };
    fetch();
  }, []);

  if (!info) return null;

  return (
    <div className="shrink-0">
      <div className="text-[max(10.5px,1.05vh)] tracking-wider opacity-70 mb-1 panel-header-bracket border-t border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] pt-1">
        HARDWARE
      </div>
      <div className="text-[max(10.5px,1.05vh)] text-muthur-secondary space-y-0.5">
        <div className="flex justify-between">
          <span className="opacity-70">MFR</span>
          <span className="truncate ml-2">{info.manufacturer}</span>
        </div>
        <div className="flex justify-between">
          <span className="opacity-70">MDL</span>
          <span className="truncate ml-2">{info.model}</span>
        </div>
        <div className="flex justify-between">
          <span className="opacity-70">TYPE</span>
          <span>{info.chassis}</span>
        </div>
      </div>
    </div>
  );
}
