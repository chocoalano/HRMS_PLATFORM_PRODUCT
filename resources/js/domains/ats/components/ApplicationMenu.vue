<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { EllipsisIcon } from '@lucide/vue';
import { computed } from 'vue';

import { Button } from '@/shared/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/shared/components/ui/dropdown-menu';
import { Spinner } from '@/shared/components/ui/spinner';
import { stillRuns, targets } from '../schemas/pipeline';
import type { ApplicationStatus, Stage } from '../types/pipeline';

/** What can be done with one application, reachable by keyboard: moving it and ending it. */
const props = defineProps<{
    /** Whose application, for the button's name. */
    name: string;
    stages: Stage[];
    card: { stage_id: number; status: ApplicationStatus };
    allowed: { forward: boolean; end: boolean };
    /** The application's page, when the menu is not already on it. */
    href?: string;
    busy?: boolean;
    /** Shows the words beside the icon. */
    labelled?: boolean;
}>();

defineEmits<{ move: [stage: Stage]; withdraw: [] }>();

const stagesToGo = computed(() => targets(props.stages, props.card, props.allowed));
const canWithdraw = computed(() => props.allowed.end && stillRuns(props.card.status));
</script>

<template>
    <DropdownMenu v-if="href || stagesToGo.length || canWithdraw">
        <DropdownMenuTrigger as-child>
            <Button
                :variant="labelled ? 'outline' : 'ghost'"
                :size="labelled ? 'default' : 'icon-sm'"
                :aria-label="`Tindakan untuk ${name}`"
                :disabled="busy"
                :aria-busy="busy"
            >
                <Spinner v-if="busy" />
                <EllipsisIcon v-else aria-hidden="true" />
                <span v-if="labelled">Pindahkan</span>
            </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" class="w-auto min-w-52">
            <DropdownMenuItem v-if="href" as-child>
                <Link :href="href">Buka lamaran</Link>
            </DropdownMenuItem>
            <template v-if="stagesToGo.length">
                <DropdownMenuSeparator v-if="href" />
                <DropdownMenuLabel class="text-xs text-muted-foreground">Pindahkan ke</DropdownMenuLabel>
                <DropdownMenuItem
                    v-for="stage in stagesToGo"
                    :key="stage.id"
                    :variant="stage.kind === 'rejected' ? 'destructive' : 'default'"
                    @select="$emit('move', stage)"
                >
                    {{ stage.name }}
                </DropdownMenuItem>
            </template>
            <template v-if="canWithdraw">
                <DropdownMenuSeparator />
                <DropdownMenuItem @select="$emit('withdraw')">Catat mundur</DropdownMenuItem>
            </template>
        </DropdownMenuContent>
    </DropdownMenu>
</template>
