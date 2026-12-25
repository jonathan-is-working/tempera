import { useEffect, useRef, useState } from "react";

type Swatch = { name: string; color: string; locked?: boolean };

interface CanvasProps {
  swatches: Swatch[];
  onPick: (swatch: Swatch) => void;
}

const COLUMNS = 5;

/* Draws one square per pigment. */
export function Canvas({ swatches, onPick }: CanvasProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState<string | null>(null);

  useEffect(() => {
    if (active !== null) ref.current?.focus();
  }, [active]);

  return (
    <div ref={ref} className="canvas" style={{ columnCount: COLUMNS }}>
      {swatches.map((swatch) => (
        <button
          key={swatch.name}
          disabled={swatch.locked ?? false}
          onClick={() => {
            setActive(swatch.name);
            onPick(swatch);
          }}
        >
          {`${swatch.name}: ${swatch.color}`}
        </button>
      ))}
    </div>
  );
}
