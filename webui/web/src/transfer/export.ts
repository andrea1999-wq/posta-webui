import { api } from '../core/api';

/** The browser downloads it by itself: it can be larger than the memory. */
export async function startExport(accountId: string, folder: string | null, password?: string): Promise<string> {
  const id = crypto.randomUUID();
  // Not in the address, which stays in the history. `locked`: without it the server refuses, rather than leave the file open.
  if (password) await api.exportLock(id, password);
  const a = document.createElement('a');
  a.href = `/api/export?id=${id}&accountId=${encodeURIComponent(accountId)}${folder ? `&folder=${encodeURIComponent(folder)}` : ''}${password ? '&locked=1' : ''}`;
  a.download = '';
  document.body.append(a);
  a.click();
  a.remove();
  return id;
}
