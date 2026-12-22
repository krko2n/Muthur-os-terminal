import { lazy, Suspense } from 'react';
import AIPanel from './AIPanel';
import NetworkStatus from './NetworkStatus';
import { GlobeIcon } from './SystemIcons';

// The globe pulls in three.js (the largest chunk). Load it after the shell,
// panels and keyboard are on screen instead of blocking startup.
const Globe = lazy(() => import('./Globe'));

interface RightPanelProps {
  systemStats: any;
}

export default function RightPanel({ systemStats }: RightPanelProps) {
  return (
    <div className="h-full flex flex-col py-[1.5vh] px-[1vh] gap-[0.8vh] min-h-0">
      {/* Globe */}
      <div className="h-[31vh] shrink-0 flex flex-col">
        <div className="text-[max(10.5px,1.3vh)] tracking-widest opacity-50 mb-[0.3vh] flex items-center gap-[0.5vh]">
          <GlobeIcon size={14} />
          ORBITAL DISPLAY
        </div>
        <div className="flex-1 min-h-0">
          <Suspense fallback={<div className="h-full flex items-center justify-center text-[max(10.5px,1.1vh)] tracking-widest opacity-40">ACQUIRING ORBIT...</div>}>
            <Globe />
          </Suspense>
        </div>
      </div>

      {/* Network */}
      <NetworkStatus systemStats={systemStats} />

      {/* AI Chat */}
      <div className="flex-1 min-h-0 flex flex-col">
        <AIPanel />
      </div>
    </div>
  );
}
