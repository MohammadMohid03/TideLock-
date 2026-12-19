'use client';

import { createContext, useCallback, useContext, useState, type ReactNode } from 'react';
import { explorer } from '@/lib/config';

type Toast = { id: number; kind: 'ok' | 'err' | 'info'; text: string; sig?: string };
const Ctx = createContext<(t: Omit<Toast, 'id'>) => void>(() => {});

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const push = useCallback((t: Omit<Toast, 'id'>) => {
    const id = Date.now() + Math.random();
    setToasts((all) => [...all, { ...t, id }]);
    setTimeout(() => setToasts((all) => all.filter((x) => x.id !== id)), t.kind === 'err' ? 12_000 : 7_000);
  }, []);
  return (
    <Ctx.Provider value={push}>
      {children}
      <div className="fixed bottom-4 right-4 z-50 flex w-96 max-w-[calc(100vw-2rem)] flex-col gap-2">
        {toasts.map((t) => (
          <div
            key={t.id}
            role="status"
            className={`card !p-3 text-sm shadow-xl ${t.kind === 'err' ? '!border-coral/60' : t.kind === 'ok' ? '!border-tide/60' : ''}`}
          >
            <div className="break-words">{t.text}</div>
            {t.sig && (
              <a className="mt-1 block font-mono text-xs text-tide underline" href={explorer('tx', t.sig)} target="_blank" rel="noreferrer">
                view transaction ↗
              </a>
            )}
          </div>
        ))}
      </div>
    </Ctx.Provider>
  );
}

export const useToast = () => useContext(Ctx);
