// The http workload in C: THREADS pthreads, each with its own kqueue event loop on one shared non-blocking
// listener (SO_REUSEPORT does not balance connections on macOS); minimal HTTP/1.1 keep-alive. Usage: server PORT
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/socket.h>
#include <unistd.h>

#define BUF 8192
static const char RESPONSE[] = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 13\r\n\r\nHello, World!";
static int listener;

struct conn { int fd, len; char buf[BUF]; };

static void nonblock(int fd) { fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK); }

// read what is there, answer every complete request; 0 when the connection is closed
static int serve(struct conn *c) {
    for (;;) {
        int n = (int)read(c->fd, c->buf + c->len, BUF - c->len);
        if (n == 0 || (n < 0 && errno != EAGAIN) || (n < 0 && c->len == BUF)) return 0;
        if (n < 0) return 1;
        c->len += n;
        char out[16 * sizeof RESPONSE];
        int answers = 0, start = 0;
        char *end;
        while ((end = memmem(c->buf + start, c->len - start, "\r\n\r\n", 4)) != NULL) {
            start = (int)(end - c->buf) + 4;
            memcpy(out + answers * (sizeof RESPONSE - 1), RESPONSE, sizeof RESPONSE - 1);
            if (++answers == 16) {
                if (write(c->fd, out, answers * (sizeof RESPONSE - 1)) < 0) return 0;
                answers = 0;
            }
        }
        if (answers && write(c->fd, out, answers * (sizeof RESPONSE - 1)) < 0) return 0;
        memmove(c->buf, c->buf + start, c->len - start);
        c->len -= start;
    }
}

static void *worker(void *arg) {
    (void)arg;
    int kq = kqueue();
    struct kevent ev, evs[64];
    EV_SET(&ev, listener, EVFILT_READ, EV_ADD, 0, 0, NULL);
    kevent(kq, &ev, 1, NULL, 0, NULL);
    for (;;) {
        int n = kevent(kq, NULL, 0, evs, 64, NULL);
        for (int i = 0; i < n; i++) {
            if ((int)evs[i].ident == listener) {
                int fd;
                while ((fd = accept(listener, NULL, NULL)) >= 0) {
                    nonblock(fd);
                    int one = 1;
                    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
                    struct conn *c = calloc(1, sizeof *c);
                    c->fd = fd;
                    EV_SET(&ev, fd, EVFILT_READ, EV_ADD, 0, 0, c);
                    kevent(kq, &ev, 1, NULL, 0, NULL);
                }
            } else {
                struct conn *c = evs[i].udata;
                if (!serve(c)) {
                    close(c->fd);  // closing removes it from the kqueue
                    free(c);
                }
            }
        }
    }
    return NULL;
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    const char *t = getenv("THREADS");
    int threads = t ? atoi(t) : 28;
    listener = socket(AF_INET, SOCK_STREAM, 0);
    int one = 1;
    setsockopt(listener, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(atoi(argv[1])), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    if (bind(listener, (struct sockaddr *)&a, sizeof a) || listen(listener, 1024)) { perror("listen"); return 1; }
    nonblock(listener);
    pthread_t th[threads];
    for (int i = 0; i < threads; i++) pthread_create(&th[i], NULL, worker, NULL);
    for (int i = 0; i < threads; i++) pthread_join(th[i], NULL);
}
