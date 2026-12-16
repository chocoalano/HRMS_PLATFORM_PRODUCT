<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { PlusIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { pipelineRoutes } from '../api/pipeline';
import { applicationStatusLabels, applicationStatusVariant, openingsFor } from '../schemas/pipeline';
import type { Applied, Opening } from '../types/pipeline';
import ApplyDialog from './ApplyDialog.vue';

/** What one candidate has applied for, and putting them forward for another opening. */
const props = defineProps<{
    tenant: string;
    candidate: { id: number; name: string };
    applications: Applied[];
    openings: Opening[];
    /** Why the candidate cannot be put forward now, when they cannot. */
    blocked: string | null;
}>();

const applying = ref(false);
const available = computed(() => openingsFor(props.openings, props.applications));
</script>

<template>
    <Card data-tour="lamaran">
        <CardHeader>
            <h2 class="text-base font-medium">Lamaran</h2>
            <CardDescription>Lowongan yang pernah diikuti, yang terbaru paling atas.</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <p v-if="!applications.length" class="text-sm text-muted-foreground">Belum pernah dilamarkan.</p>
            <ul v-else class="divide-y">
                <li v-for="one in applications" :key="one.id" class="py-3 first:pt-0 last:pb-0">
                    <Link
                        :href="pipelineRoutes.application(one.id)"
                        class="flex flex-col gap-1 rounded-md p-1 outline-none hover:bg-muted/50 focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <span class="flex flex-wrap items-center justify-between gap-2 text-sm">
                            <span class="min-w-0 font-medium break-words">{{ one.title }}</span>
                            <Badge :variant="applicationStatusVariant(one.status)">
                                {{ applicationStatusLabels[one.status] }}
                            </Badge>
                        </span>
                        <span class="text-sm break-words text-muted-foreground">
                            {{ one.number }} · {{ one.position_title }} · tahap {{ one.stage }}
                        </span>
                    </Link>
                </li>
            </ul>
            <p v-if="blocked" class="text-sm text-muted-foreground">{{ blocked }}</p>
            <Button v-else variant="outline" size="sm" class="w-fit" @click="applying = true">
                <PlusIcon aria-hidden="true" />
                Lamarkan ke lowongan
            </Button>
        </CardContent>
    </Card>

    <ApplyDialog
        :tenant="tenant"
        :candidate="applying ? candidate : null"
        :openings="available"
        @close="applying = false"
    />
</template>
