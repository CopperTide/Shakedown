import sys
import pytest
from mcp_remote.stdio import StdioTransport
from mcp_remote.transport import McpFailure

PROGRAM = '''
import sys,json
for line in sys.stdin:
 m=json.loads(line)
 if 'id' not in m:continue
 result={'protocolVersion':'2025-11-25'} if m['method']=='initialize' else {'tools':[]}
 print(json.dumps({'jsonrpc':'2.0','id':m['id'],'result':result}),flush=True)
'''


def test_real_child_handshake_and_cleanup():
    client=StdioTransport([sys.executable,'-u','-c',PROGRAM])
    try:
        client.initialize()
        assert client.tools()=={}
    finally:client.close()
    assert client.process.poll() is not None


def test_timeout_terminates_child():
    client=StdioTransport([sys.executable,'-c','import time;time.sleep(30)'],timeout=0.05)
    try:
        with pytest.raises(McpFailure,match='timed out'):client.initialize()
    finally:client.close()
    assert client.process.poll() is not None
