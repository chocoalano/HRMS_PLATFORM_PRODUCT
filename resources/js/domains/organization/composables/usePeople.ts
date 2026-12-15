import { computed } from 'vue';

import type { Colleague, RouteProblem } from '../types';

export const problemLabels: Record<RouteProblem, string> = {
    no_manager: 'Belum punya atasan',
    manager_left: 'Atasannya sudah berhenti',
    no_account: 'Penyetuju belum punya akun',
    cycle: 'Susunan atasannya berputar',
};

/** Names for the ids the structure refers to people by. */
export function usePeople(people: () => Colleague[]) {
    const byId = computed(() => new Map(people().map((person) => [person.id, person])));
    const name = (id: number | null) => (id === null ? '—' : (byId.value.get(id)?.name ?? 'Sudah tidak bekerja'));
    const choices = computed(() =>
        people().map((person) => ({ value: person.id.toString(), label: `${person.name} (${person.number})` })),
    );

    return { name, choices };
}
