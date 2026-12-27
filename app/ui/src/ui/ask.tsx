// Questions that can be asked from anywhere: `await ask(...)`, `await askText(...)`.

import { useState } from 'react';
import { create } from 'zustand';
import { Btn, Dialog } from './controls';

interface Question {
  title: string;
  text?: string;
  yes: string;
  /** A second way to say yes. */
  other?: string;
  bad?: boolean;
  field?: { value: string; label: string };
  /** `null` is Cancel, and `''` the other button. */
  done: (answer: string | null) => void;
}
const useQuestion = create<{ q: Question | null }>(() => ({ q: null }));

const put = (q: Omit<Question, 'done'>) =>
  new Promise<string | null>((done) => {
    useQuestion.getState().q?.done(null);
    useQuestion.setState({ q: { ...q, done: (a) => { useQuestion.setState({ q: null }); done(a); } } });
  });

export const ask = async (title: string, text: string, yes: string, bad = false) => (await put({ title, text, yes, bad })) !== null;
/** A choice between two ways to go on. `null` when neither was wanted. */
export const askWhich = async (title: string, text: string, yes: string, other: string): Promise<boolean | null> => {
  const answer = await put({ title, text, yes, other });
  return answer === null ? null : answer !== '';
};
export const askText = (title: string, value: string, yes = 'Save', text?: string) => put({ title, text, yes, field: { value, label: title } });

export function Questions() {
  const q = useQuestion((s) => s.q);
  return q && <Box key={q.title + q.text} q={q} />;
}

function Box({ q }: { q: Question }) {
  const [value, setValue] = useState(q.field?.value ?? '');
  const can = !q.field || !!value.trim();
  return (
    <Dialog onClose={() => q.done(null)} label={q.title}>
      <form onSubmit={(e) => { e.preventDefault(); if (can) q.done(q.field ? value.trim() : 'yes'); }}>
        <h2>{q.title}</h2>
        {q.text && <p className="dim">{q.text}</p>}
        {q.field && (
          <input className="field" style={{ width: '100%', marginTop: 14 }} autoFocus value={value} maxLength={60} spellCheck={false} aria-label={q.field.label}
            onFocus={(e) => e.target.select()} onChange={(e) => setValue(e.target.value)} />
        )}
        <div className="foot">
          <Btn onClick={() => q.done(null)}>Cancel</Btn>
          {q.other && <Btn onClick={() => q.done('')}>{q.other}</Btn>}
          <button type="submit" className={`btn ${q.bad ? 'bad' : 'key'}`} disabled={!can} data-first={!q.field || undefined}>{q.yes}</button>
        </div>
      </form>
    </Dialog>
  );
}
