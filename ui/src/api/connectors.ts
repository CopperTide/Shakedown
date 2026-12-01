import { post } from './client';
import type { ApiOperation } from '@/features/editors/world/catalog/schema';
export interface Discovery { checked_at: string; operations: ApiOperation[]; schema_context: unknown; scope: string }
export const discoverConnector = (url: string, protocol: 'mcp' | 'openapi', key?: string) => post<Discovery>('/api/connectors/discover', { url, protocol, key: key || null });
