<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Label } from '@/shared/components/ui/label';
import { Progress } from '@/shared/components/ui/progress';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { organizationRoutes } from '../api/routes';
import type { Poll } from '../types';

const props = defineProps<{
    poll: Poll;
    id: number;
    tenant: string;
    /** A reader votes here; whoever keeps it only counts. */
    ballot?: boolean;
}>();

const form = useForm({ tenant: props.tenant, option: props.poll.choice });
const changing = ref(false);
const asking = computed(() => props.ballot && (props.poll.choice === null || changing.value));

const total = computed(() => props.poll.results?.reduce((sum, votes) => sum + votes, 0) ?? 0);
const share = (votes: number) => (total.value ? Math.round((votes / total.value) * 100) : 0);

function vote() {
    form.put(organizationRoutes.announcementVote(props.id), {
        preserveScroll: true,
        onSuccess: () => (changing.value = false),
    });
}
</script>

<template>
    <div class="flex flex-col gap-3 rounded-lg border p-4">
        <p :id="`polling-${id}`" class="text-sm font-medium break-words">{{ poll.question }}</p>

        <form v-if="asking" class="flex flex-col gap-3" @submit.prevent="vote">
            <RadioGroup
                :model-value="form.option === null ? '' : String(form.option)"
                :aria-labelledby="`polling-${id}`"
                @update:model-value="form.option = Number($event)"
            >
                <div v-for="(option, place) in poll.options" :key="place" class="flex items-center gap-2">
                    <RadioGroupItem :id="`polling-${id}-${place}`" :value="String(place)" />
                    <Label :for="`polling-${id}-${place}`" class="font-normal break-words">{{ option }}</Label>
                </div>
            </RadioGroup>
            <p v-if="form.errors.option" class="text-sm text-destructive">{{ form.errors.option }}</p>
            <div class="flex flex-wrap gap-2">
                <Button type="submit" size="sm" :disabled="form.processing || form.option === null">
                    {{ form.processing ? 'Mengirim…' : 'Kirim pilihan' }}
                </Button>
                <Button v-if="changing" type="button" size="sm" variant="ghost" @click="changing = false">Batal</Button>
            </div>
        </form>

        <template v-else-if="poll.results">
            <ul class="flex flex-col gap-3">
                <li v-for="(option, place) in poll.options" :key="place" class="flex flex-col gap-1">
                    <div class="flex flex-wrap items-baseline justify-between gap-2 text-sm">
                        <span class="break-words" :class="{ 'font-medium': poll.choice === place }">
                            {{ option }}
                            <span v-if="poll.choice === place" class="text-muted-foreground">(pilihan Anda)</span>
                        </span>
                        <span class="text-muted-foreground">
                            {{ `${poll.results[place]} suara (${share(poll.results[place])}%)` }}
                        </span>
                    </div>
                    <Progress :model-value="share(poll.results[place])" :aria-label="option" />
                </li>
            </ul>
            <Button v-if="ballot" size="sm" variant="ghost" class="self-start" @click="changing = true">
                Ganti pilihan
            </Button>
        </template>
    </div>
</template>
