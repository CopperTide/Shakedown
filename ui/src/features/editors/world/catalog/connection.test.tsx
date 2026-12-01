// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import ConnectAccount from './ConnectAccount';
import { netsuiteMetadata } from './VendorConnectionHelp';
import { discoverConnector } from '@/api/connectors';
import { addKey } from '@/api/models';
vi.mock('@/api/connectors', () => ({ discoverConnector: vi.fn() }));
vi.mock('@/api/models', () => ({ addKey: vi.fn() }));
afterEach(() => { cleanup(); vi.resetAllMocks(); });
const result = { checked_at: '2026-11-28T12:00:00Z', operations: [{ name: 'GET /orders', description: 'List orders', schema: {} }], schema_context: null, scope: 'Advertised capabilities only.' };

it('discovers only when requested and hides stale results after endpoint changes', async () => {
  vi.mocked(discoverConnector).mockResolvedValue(result);
  const { rerender } = render(<ConnectAccount url="https://api.example.com/schema" protocol="openapi" keyName="erp" />);
  expect(discoverConnector).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Connect and inspect' }));
  await screen.findByText('GET /orders');
  expect(discoverConnector).toHaveBeenCalledWith('https://api.example.com/schema', 'openapi', 'erp');
  rerender(<ConnectAccount url="https://api.example.com/schema" protocol="openapi" />);
  expect(screen.queryByText('GET /orders')).toBeNull();
  rerender(<ConnectAccount url="https://other.example.com/schema" protocol="openapi" keyName="erp" />);
  expect(screen.queryByText('GET /orders')).toBeNull();
});

it('stores a token separately and passes only its reference to discovery', async () => {
  vi.mocked(addKey).mockResolvedValue({ name: 'erp' } as Awaited<ReturnType<typeof addKey>>);
  vi.mocked(discoverConnector).mockResolvedValue(result);
  const onKey = vi.fn();
  render(<ConnectAccount url="https://api.example.com/schema" protocol="openapi" onKey={onKey} />);
  fireEvent.change(screen.getByLabelText('Credential name'), { target: { value: 'erp' } });
  fireEvent.change(screen.getByLabelText('Bearer access token'), { target: { value: 'private-access-token' } });
  fireEvent.click(screen.getByRole('button', { name: 'Connect and inspect' }));
  await waitFor(() => expect(onKey).toHaveBeenCalledWith('erp'));
  expect(addKey).toHaveBeenCalledWith({ name: 'erp', kind: 'custom', secret: 'private-access-token', base_url: 'https://api.example.com/schema' });
  expect(discoverConnector).toHaveBeenCalledWith('https://api.example.com/schema', 'openapi', 'erp');
  expect((screen.getByLabelText('Bearer access token') as HTMLInputElement).value).toBe('');
});

it('shows a connection failure without claiming success', async () => {
  vi.mocked(discoverConnector).mockRejectedValue(new Error('Connector returned HTTP 401.'));
  render(<ConnectAccount url="https://api.example.com/schema" protocol="openapi" />);
  fireEvent.click(screen.getByRole('button', { name: 'Connect and inspect' }));
  expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'Connector returned HTTP 401.');
  expect(screen.queryByRole('status')).toBeNull();
});

it('normalizes NetSuite sandbox IDs without accepting arbitrary URLs', () => {
  expect(netsuiteMetadata('123_SB1')).toBe('https://123-sb1.suitetalk.api.netsuite.com/services/rest/record/v1/metadata-catalog?select=customer,salesorder');
  expect(netsuiteMetadata('https://attacker.test')).toBeNull();
});
