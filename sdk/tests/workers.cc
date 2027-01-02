#include "../chromium/lorica_workers.h"

#include <cassert>

int main() {
  lorica::fingerprint::Workers<int, int> workers;
  workers.BeginEnumeration();
  workers.NestedCreated(3, 2);
  workers.NestedCreated(2, 1);
  workers.NestedCreated(4, 1);
  workers.NestedCreated(5, 6);
  workers.NestedCreated(6, 5);
  workers.NestedCreated(7, 8);
  assert(!workers.Lookup(3));
  workers.DocumentCreated(1, 42);
  workers.EndEnumeration();
  workers.DocumentCreated(8, 54);
  assert(!workers.Lookup(5) && !workers.Lookup(6) && !workers.Lookup(7));
  assert(workers.Lookup(3) == 42 && workers.Lookup(4) == 42);
  workers.NestedCreated(9, 3);
  assert(workers.Lookup(9) == 42);
  workers.Remove(1);
  assert(!workers.Lookup(1));
  workers = {};
  assert(!workers.Lookup(9));
}
