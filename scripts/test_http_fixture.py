"""경량 127.0.0.1 HTTP 픽스처 서버 (tests/runtime_ext_test.sn AOT/VM 통합 검증용)."""

import argparse
from http.server import BaseHTTPRequestHandler, HTTPServer


class OkHandler(BaseHTTPRequestHandler):
    def do_GET(self) -> None:
        body = b"SYNAPSE_OK"
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: object) -> None:
        return


class ReusableHTTPServer(HTTPServer):
    allow_reuse_address = True


def main() -> None:
    parser = argparse.ArgumentParser(description="Local HTTP fixture server for runtime_ext_test.sn")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=18923)
    args = parser.parse_args()

    server = ReusableHTTPServer((args.host, args.port), OkHandler)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
