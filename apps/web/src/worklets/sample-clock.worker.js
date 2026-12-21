// Only keeps time. A hidden page's own timers may run once a second, which is
// far too slow to sample a microphone; a worker's are not slowed with the page.
self.onmessage = (event) => {
  setInterval(() => self.postMessage(null), event.data);
};
