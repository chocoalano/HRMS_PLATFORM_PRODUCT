<script setup lang="ts">
import { Trash2Icon } from '@lucide/vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { formatDate } from '@/shared/lib/format';
import { useRemoval } from '../composables/useFeedback';
import { visibilityLabels } from '../schemas/performance';
import type { Feedback } from '../types/performance';

const props = defineProps<{ tenant: string; items: Feedback[] }>();

const { removing, busy, remove } = useRemoval(props.tenant);
</script>

<template>
    <ul class="flex min-w-0 flex-col gap-3">
        <li v-for="one in items" :key="one.id">
            <Card>
                <CardContent class="flex min-w-0 flex-col gap-2">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <p class="min-w-0 text-sm break-words">
                            <span class="font-medium">{{ one.author }}</span>
                            <span class="text-muted-foreground"> untuk </span>
                            <span class="font-medium">{{ one.recipient }}</span>
                        </p>
                        <span class="flex items-center gap-2">
                            <Badge variant="outline">{{ visibilityLabels[one.visibility] }}</Badge>
                            <span class="text-sm text-muted-foreground">{{ formatDate(one.given_on) }}</span>
                            <Button
                                v-if="one.removable"
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="`Hapus dari ${one.author} untuk ${one.recipient}`"
                                @click="removing = one.id"
                            >
                                <Trash2Icon aria-hidden="true" />
                            </Button>
                        </span>
                    </div>
                    <p class="break-words whitespace-pre-line">{{ one.body }}</p>
                </CardContent>
            </Card>
        </li>
    </ul>
    <ConfirmDialog
        :open="removing !== null"
        title="Hapus tulisan ini?"
        description="Tulisan yang dihapus tidak bisa dikembalikan."
        confirm-label="Hapus"
        destructive
        :processing="busy"
        @update:open="(open) => !open && (removing = null)"
        @confirm="remove"
    />
</template>
