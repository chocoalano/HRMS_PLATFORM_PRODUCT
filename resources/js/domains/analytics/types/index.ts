/** One step of getting started, as the dashboard is given it. */
export type Step = {
    key:
        | 'roles'
        | 'structure'
        | 'employees'
        | 'sites'
        | 'shifts'
        | 'assignments'
        | 'linked'
        | 'my_site'
        | 'first_punch';
    done: boolean;
    /** The person may do it themselves; otherwise they wait for someone who may. */
    allowed: boolean;
    /** The application works without it. */
    optional: boolean;
};
