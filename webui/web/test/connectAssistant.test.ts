import { describe, expect, it } from 'vitest';
import { assistantRequest } from '../src/sign-in/connectAssistant';

describe('richiesta di un assistente che si collega da solo', () => {
  it('si prende solo dalla sua pagina, così come è scritta', () => {
    expect(assistantRequest('/', '?client_id=a')).toBeNull();
    expect(assistantRequest('/oauth/token', '?client_id=a')).toBeNull();
    expect(assistantRequest('/oauth/authorize', '?client_id=a&state=uno%20due')).toBe('client_id=a&state=uno+due');
    expect(assistantRequest('/oauth/authorize/', '')).toBe('');
  });
});
