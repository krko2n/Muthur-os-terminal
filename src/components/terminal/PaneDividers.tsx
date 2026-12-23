import { useRef } from 'react';
import { arrange, type Divider, type Pane } from '../../core/panes';

interface PaneDividersProps {
  panes: Pane;
  onResize: (path: Divider['path'], ratio: number) => void;
}

const percent = (fraction: number) => `${fraction * 100}%`;

/** The lines between split shells. Drag to resize, double-click to even out. */
export default function PaneDividers({ panes, onResize }: PaneDividersProps) {
  const layerRef = useRef<HTMLDivElement>(null);

  const drag = (event: React.PointerEvent, { path, direction, area }: Divider) => {
    if (!event.currentTarget.hasPointerCapture(event.pointerId) || !layerRef.current) return;
    const tab = layerRef.current.getBoundingClientRect();
    onResize(path, direction === 'row'
      ? ((event.clientX - tab.left) / tab.width - area.left) / area.width
      : ((event.clientY - tab.top) / tab.height - area.top) / area.height);
  };

  return (
    <div ref={layerRef} className="absolute inset-0 pointer-events-none">
      {arrange(panes).dividers.map((divider) => {
        const { path, direction, ratio, area } = divider;
        const sideBySide = direction === 'row';
        return (
          <div
            key={path.join('.')}
            role="separator"
            aria-label="Resize panes"
            aria-orientation={sideBySide ? 'vertical' : 'horizontal'}
            aria-valuenow={Math.round(ratio * 100)}
            className={`pane-divider ${sideBySide ? 'pane-divider-vertical' : 'pane-divider-horizontal'}`}
            style={sideBySide
              ? { left: percent(area.left + area.width * ratio), top: percent(area.top), height: percent(area.height) }
              : { top: percent(area.top + area.height * ratio), left: percent(area.left), width: percent(area.width) }}
            onPointerDown={(event) => event.currentTarget.setPointerCapture(event.pointerId)}
            // Dragging must not select text.
            onMouseDown={(event) => event.preventDefault()}
            onPointerMove={(event) => drag(event, divider)}
            onDoubleClick={() => onResize(path, 0.5)}
          />
        );
      })}
    </div>
  );
}
