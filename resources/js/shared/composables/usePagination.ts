import { computed } from 'vue';

import type { PaginatorLink } from '@/shared/types';

/** What a paginator's links say: the first is "previous", the last "next", the rest are numbers. */
export function usePagination(links: () => PaginatorLink[]) {
    const last = computed(() => links().length - 1);
    const isEdge = (index: number) => index === 0 || index === last.value;

    function pageLabel(link: PaginatorLink, index: number): string {
        if (index === 0) {
            return 'Sebelumnya';
        }

        return index === last.value ? 'Berikutnya' : link.label;
    }

    return { last, isEdge, pageLabel };
}
