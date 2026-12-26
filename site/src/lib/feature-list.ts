// The feature list joined with the names from the source, for the pages. A
// list with an error stops the build.
import * as written from '../data/features.mjs';
import elements from '../data/elements.json';
import properties from '../data/properties.json';
import tree from '../data/tree.json';
import { buildFeatures } from './features.mjs';

const { areas, count, total, errors } = buildFeatures(written, { elements, properties, tree });
if (errors.length) throw new Error(`src/data/features.mjs:\n${errors.join('\n')}`);

export { areas, count, total };
