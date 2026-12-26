<script setup lang="ts">
import { KeyRoundIcon, PencilIcon, PowerIcon } from '@lucide/vue';
import { ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDateTime } from '@/shared/lib/format';
import { useSecretRotation, useSubscriptionSwitch } from '../composables/useSubscriptions';
import { eventClassLabels, eventClassTones } from '../schemas/labels';
import type { CatalogEvent, SecretRules, Subscription } from '../types';
import SecretRefField from './SecretRefField.vue';
import SubscriptionForm from './SubscriptionForm.vue';

/** One receiver: where it is, what it asks for, how its secret is kept, and what may be done with it. */
const props = defineProps<{
    tenant: string;
    subscription: Subscription;
    events: CatalogEvent[];
    rules: SecretRules;
    localAllowed: boolean;
}>();

const editing = ref(false);
const rotating = ref(false);
const { form: switching, set } = useSubscriptionSwitch(props.tenant);
const { form: rotation, secret, problem, rotate } = useSecretRotation(props.tenant, props.rules);
</script>

<template>
    <Card>
        <CardHeader>
            <div class="flex flex-wrap items-center gap-2">
                <h3 class="text-base font-medium">{{ subscription.name }}</h3>
                <Badge :variant="subscription.active ? 'default' : 'outline'">{{
                    subscription.active ? 'Aktif' : 'Nonaktif'
                }}</Badge>
                <Badge v-if="subscription.failures > 0" variant="destructive"
                    >{{ subscription.failures }} kegagalan beruntun</Badge
                >
                <Badge v-if="subscription.secret_stale" variant="destructive">Perlu diganti</Badge>
            </div>
            <CardDescription class="break-all">{{ subscription.url }}</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-3 text-sm">
            <ul class="flex flex-wrap gap-1.5" aria-label="Pola event">
                <li v-for="pattern in subscription.patterns" :key="pattern">
                    <code class="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">{{ pattern }}</code>
                </li>
            </ul>
            <div class="flex flex-wrap items-center gap-2">
                <Badge v-for="one in subscription.data_classes" :key="one" :variant="eventClassTones[one]">{{
                    eventClassLabels[one]
                }}</Badge>
            </div>
            <p v-if="subscription.free_text_events.length" class="text-muted-foreground">
                Event usang yang disebut namanya dan membawa teks bebas yang ditulis orang; ganti ke versi barunya, lalu
                hentikan:
                <span class="font-mono text-xs">{{ subscription.free_text_events.join(', ') }}</span>
            </p>
            <Notice v-if="subscription.secret_stale" tone="danger">
                Variabel rahasia ini tidak berawalan
                <code class="font-mono text-xs">{{ rules.env_prefix }}</code>, jadi pengiriman gagal sampai rahasianya
                diputar ke variabel berawalan itu atau ke rahasia terenkripsi.
            </Notice>
            <p>
                <template v-if="subscription.secret_kind === 'env' && subscription.secret_reference">
                    Rahasia dari variabel lingkungan
                    <code class="rounded bg-muted px-1 py-0.5 font-mono text-xs">{{
                        subscription.secret_reference
                    }}</code>
                </template>
                <template v-else>Rahasia tersimpan terenkripsi dan tidak ditampilkan lagi.</template>
                <span v-if="subscription.rotated_at" class="block text-muted-foreground">
                    Diputar {{ formatDateTime(subscription.rotated_at) }}; rahasia lama ikut menandatangani sampai 24
                    jam kemudian.
                </span>
            </p>
            <div class="flex flex-wrap gap-2">
                <Button size="sm" variant="outline" @click="editing = true">
                    <PencilIcon aria-hidden="true" />
                    Ubah
                </Button>
                <Button size="sm" variant="outline" @click="rotating = true">
                    <KeyRoundIcon aria-hidden="true" />
                    Putar rahasia
                </Button>
                <Button
                    size="sm"
                    variant="outline"
                    :disabled="switching.processing"
                    @click="set(subscription.id, !subscription.active)"
                >
                    <PowerIcon aria-hidden="true" />
                    {{ subscription.active ? 'Nonaktifkan' : 'Aktifkan' }}
                </Button>
            </div>
        </CardContent>

        <SubscriptionForm
            v-if="editing"
            v-model:open="editing"
            :tenant="tenant"
            :events="events"
            :rules="rules"
            :local-allowed="localAllowed"
            :subscription="subscription"
        />
        <ConfirmDialog
            v-model:open="rotating"
            :title="`Putar rahasia ${subscription.name}?`"
            description="Rahasia baru menandatangani pengiriman mulai sekarang. Penerima harus diberi tahu."
            confirm-label="Putar rahasia"
            :processing="rotation.processing"
            @confirm="rotate(subscription.id, () => (rotating = false))"
        >
            <SecretRefField
                :id="`rotate-${subscription.id}`"
                v-model="secret.text"
                v-model:mode="secret.mode"
                :rules="rules"
                :saved="{ kind: subscription.secret_kind, reference: subscription.secret_reference }"
                rotating
                :error="problem ?? (rotation.errors as Record<string, string | undefined>).secret"
            />
        </ConfirmDialog>
    </Card>
</template>
