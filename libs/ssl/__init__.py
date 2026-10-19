"""ssl: TLS for a socket, done by the modem (a CPython subset)."""
# Honeycrisp does the handshake (Threadsnake can't in useful time), on the
# host for the desktop and inside the page on the web; the guest's bytes are
# plaintext only between it and Honeycrisp. Certificates are checked against
# the usual roots (or a host's pin, the machine's setting); CERT_NONE skips
# that for one connection, and the modem's log says so.
import socket as _socket

CERT_NONE = 0
CERT_OPTIONAL = 1
CERT_REQUIRED = 2
PROTOCOL_TLS_CLIENT = 16
PROTOCOL_TLS = 2


class SSLError(OSError):
    pass


class SSLCertVerificationError(SSLError):
    pass


class SSLContext:
    """What a wrapped socket checks: verify_mode and check_hostname."""

    def __init__(self, protocol=PROTOCOL_TLS_CLIENT):
        self.protocol = protocol
        self.verify_mode = CERT_REQUIRED
        self.check_hostname = True

    def load_default_certs(self, purpose=None):
        pass

    def wrap_socket(self, sock, server_side=False, do_handshake_on_connect=True, suppress_ragged_eofs=True, server_hostname=None):
        if server_side:
            raise ValueError('server_side: the modem only dials out')
        if not server_hostname:
            raise ValueError('check_hostname requires server_hostname')
        why = sock._starttls(server_hostname, self.verify_mode != CERT_NONE)
        if why is None:
            return sock
        if why.startswith('certificate:'):
            raise SSLCertVerificationError('[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: ' + why[13:])
        raise SSLError(why)


def create_default_context(purpose=None, cafile=None, capath=None, cadata=None):
    """A context that checks the server's certificate and its host name."""
    return SSLContext()
