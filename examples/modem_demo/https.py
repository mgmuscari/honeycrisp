"""HTTPS from the IIgs: socket and ssl over Honeycrisp's modem."""
# The modem demo (design honeycrisp-modem, decision 6). On a disk in drive
# 1, the library disk (deck, socket, ssl) in drive 2, the modem on:
# `import https` fetches HOST's front page over TLS and shows what came back.
# The TLS is Honeycrisp's (the modem's): checked against the usual roots.
import socket, ssl

HOST = 'example.com'
PORT = 443


def fetch(host, port, path):
    ctx = ssl.create_default_context()
    raw = socket.create_connection((host, port), timeout=30)
    s = ctx.wrap_socket(raw, server_hostname=host)
    s.sendall('GET ' + path + ' HTTP/1.0\r\nHost: ' + host + '\r\nUser-Agent: Honeycrisp (Apple IIgs)\r\nConnection: close\r\n\r\n')
    got = ''
    while True:
        part = s.recv(256)
        if not part:
            break
        got = got + part
    s.close()
    return got


def title(body):
    lo = body.lower()
    a = lo.find('<title>')
    b = lo.find('</title>')
    if a < 0 or b < a:
        return '(no title)'
    return body[a + 7:b].strip()


def show(host, port):
    print('Dialling ' + host + ':' + str(port) + ' over TLS...')
    page = fetch(host, port, '/')
    head, _, body = page.partition('\r\n\r\n')
    lines = head.split('\r\n')
    print(lines[0])
    for line in lines[1:]:
        name = line.split(':', 1)[0].lower()
        if name in ('content-type', 'server', 'date'):
            print(('  ' + line)[:39])     # a 40-column line would wrap to a blank one
    print('Title: ' + title(body))
    print(str(len(body)) + ' bytes of page, verified TLS')


show(HOST, PORT)
