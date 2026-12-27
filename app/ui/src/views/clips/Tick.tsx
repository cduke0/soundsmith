import { useEffect, useRef, type InputHTMLAttributes } from 'react';
import '../../styles/clips.css';

/** A checkbox. `some` shows that only a part is chosen. */
export function Tick({ some, ...rest }: { some?: boolean } & InputHTMLAttributes<HTMLInputElement>) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    ref.current!.indeterminate = !!some;
  }, [some]);
  return <input ref={ref} type="checkbox" className="tick" {...rest} />;
}
