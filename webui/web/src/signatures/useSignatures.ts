import { useQuery, useQueryClient } from '@tanstack/react-query';
import type { Me, Signature } from '../../../shared/types';
import { api } from '../core/api';

const KEY = ['signatures'];

export function useSignatures(enabled: boolean) {
  const qc = useQueryClient();
  return useQuery({
    queryKey: KEY,
    queryFn: async () => {
      const all = await api.signatures();
      // The first time the server gives a name to those written before, and notes where each one goes.
      if (!qc.getQueryData<Me>(['me'])?.preferences.signatureUse) await qc.invalidateQueries({ queryKey: ['me'] });
      return all;
    },
    enabled,
    staleTime: 5 * 60_000,
    gcTime: Infinity,
  });
}

/** Changes on the server and in what the page already knows, without reading all the pictures again. */
export function useSignatureChanges() {
  const qc = useQueryClient();
  const set = (f: (all: Signature[]) => Signature[]) => qc.setQueryData<Signature[]>(KEY, (all) => f(all ?? []));
  return {
    add: async (s: Omit<Signature, 'id'>) => {
      const made = await api.addSignature(s);
      set((all) => [...all, made]);
      return made;
    },
    change: async (s: Signature) => {
      const made = await api.changeSignature(s);
      set((all) => all.map((x) => (x.id === made.id ? made : x)));
      return made;
    },
    remove: async (id: string) => {
      await api.removeSignature(id);
      set((all) => all.filter((x) => x.id !== id));
    },
  };
}
