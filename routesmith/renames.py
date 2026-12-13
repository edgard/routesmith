"""Order dependent renames and isolate cycles from unrelated failures."""

from collections import Counter, defaultdict

from .claims import title_key
from .models import Decision, Tour


def batches(
    library: dict[int, Tour], proposals: dict[int, Decision]
) -> tuple[list[list[int]], set[int]]:
    """Return connected groups in dependency order, deferring external conflicts.

    A cycle such as a manual swap is legal in Komoot. Journal it as a group
    and write each real title once. The receiver can briefly share a name.
    """
    holders: dict[str, set[int]] = defaultdict(set)
    for i, t in library.items():
        holders[title_key(t.name)].add(i)
    deps = {i: holders[title_key(p.title)] - {i} for i, p in proposals.items()}
    target_counts = Counter(title_key(p.title) for p in proposals.values())
    deferred = {i for i, p in proposals.items() if target_counts[title_key(p.title)] > 1}
    for i in deferred:
        del deps[i]
    while blocked := {i for i in deps if deps[i] - deps.keys()}:
        deferred.update(blocked)
        for i in blocked:
            del deps[i]

    neighbors: dict[int, set[int]] = defaultdict(set)
    for i, awaited in deps.items():
        for j in awaited:
            neighbors[i].add(j)
            neighbors[j].add(i)
    groups = []
    remaining = set(deps)
    while remaining:
        component = set()
        todo = {max(remaining)}
        while todo:
            node = todo.pop()
            component.add(node)
            todo.update(neighbors[node] - component)
        remaining -= component
        order = []
        while component:
            ready = {i for i in component if not deps[i].intersection(component)}
            node = max(ready or component)
            order.append(node)
            component.remove(node)
        groups.append(order)
    return groups, deferred
